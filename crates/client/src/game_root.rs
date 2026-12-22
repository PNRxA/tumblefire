//! The one node in `main.tscn`. Puts the pieces together, once per frame:
//!
//! ```text
//! interface actions -> flow (what to do next) -> session (network, view of the arena)
//!        session events -> arena effects and sound, HUD state -> interface, drawing
//! ```

use crate::app::{Flow, Remedy, Stage, Target};
use crate::arena::{self, Arena};
use crate::args::Args;
use crate::audio::{Audio, Bus, Music};
use crate::cues::Cues;
use crate::input::{self, Device, InputReader};
use crate::net::{Backend, Demo, Laggy, Local, Remote, Scenario};
use crate::session::{News, Session};
use crate::settings::Settings;
use crate::ui::state::{HudState, ToastKind};
use crate::ui::{Action, Page, Ui};
use godot::classes::{
    CanvasLayer, DisplayServer, INode2D, InputEvent, Label, Node2D, Os, ProjectSettings,
    display_server, window,
};
use godot::global::Error;
use godot::prelude::*;
use std::hash::{BuildHasher, RandomState};
use tumblefire_core::Vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::RoomConfig;

const SETTINGS_FILE: &str = "user://settings.cfg";
/// A connection that lasted this long was fine.
const SETTLED: f64 = 10.0;
/// Time for the audio thread to let go of everything before the process ends.
const QUIT_SECONDS: f64 = 0.15;

#[derive(GodotClass)]
#[class(base = Node2D)]
pub struct GameRoot {
    args: Args,
    flow: Flow,
    session: Option<Session>,
    input: InputReader,
    /// Exists from `ready` on.
    ui: Option<Ui>,
    audio: Option<Audio>,
    arena: Option<Arena>,
    cues: Cues,
    /// Seconds until changed settings are written.
    save_in: Option<f64>,
    /// `--screen`, until it has been opened.
    screen: Option<Page>,
    /// Window settings in effect, to only touch what changed.
    window: (bool, bool),
    elapsed: f64,
    /// Seconds until the process ends, once that has been decided.
    quit_in: Option<f64>,
    /// `--net-debug`, and the time of its last line in the log.
    net_debug: Option<(Gd<Label>, f64)>,
    base: Base<Node2D>,
}

#[godot_api]
impl INode2D for GameRoot {
    fn init(base: Base<Node2D>) -> Self {
        Self {
            args: Args::default(),
            flow: Flow::default(),
            session: None,
            input: InputReader::default(),
            ui: None,
            audio: None,
            arena: None,
            cues: Cues::default(),
            save_in: None,
            screen: None,
            window: (false, true),
            elapsed: 0.0,
            quit_in: None,
            net_debug: None,
            base,
        }
    }

    fn ready(&mut self) {
        let args = Os::singleton().get_cmdline_user_args();
        let (args, errors) = Args::parse(args.as_slice().iter().map(|a| a.to_string()));
        for e in errors {
            godot_warn!("{e}");
        }
        input::register_actions();
        let (settings, new) = if args.automated() { Default::default() } else { load_settings() };
        // A name that was made up is there to stay.
        self.save_in = new.then_some(0.0);
        let me: Gd<Node> = self.to_gd().upcast();
        self.audio = Some(Audio::new(me.clone()));
        self.arena = Some(Arena::new(me.clone()));
        self.ui = Some(Ui::new(me, settings));
        if let Some(window) = self.base().get_window() {
            // Closing the window goes through `quit`, too.
            self.base().get_tree().set_auto_accept_quit(false);
            let ctx = self.ui().ctx.clone();
            window.signals().close_requested().connect(move || ctx.act(Action::Quit));
        }
        self.screen = args.screen;
        self.args = args;
        self.apply_settings();
        if self.args.net_debug {
            let mut layer = CanvasLayer::new_alloc();
            layer.set_layer(100);
            let mut label = Label::new_alloc();
            label.set_position(Vector2::new(20.0, 910.0));
            layer.add_child(&label);
            self.base_mut().add_child(&layer);
            self.net_debug = Some((label, 0.0));
        }

        let room = self.args.room.clone().map_or(RoomSelector::Quick, RoomSelector::Code);
        let in_game = matches!(self.screen, Some(Page::Pause | Page::Scoreboard));
        let start = match &self.args.connect {
            _ if self.args.demo.is_some() => self.args.demo.map(Target::Demo),
            _ if self.args.local => Some(Target::Offline),
            Some(url) => Some(Target::Server { url: url.clone(), room }),
            None if in_game => Some(Target::Demo(Scenario::Round)),
            None => None,
        };
        match start {
            Some(target) => self.start(target),
            None => self.open_requested_page(),
        }
        self.update_music();
    }

    /// Runs at the simulation rate (60 Hz) regardless of the frame rate.
    fn physics_process(&mut self, _dt: f64) {
        if self.flow.stage() != Stage::Playing || self.frozen() || self.quit_in.is_some() {
            return;
        }
        let captured = self.ui().captures_input();
        let mouse = self.screen_to_world(self.base().get_global_mouse_position());
        let Some(session) = &mut self.session else { return };
        if self.args.autoplay {
            return session.autoplay();
        }
        let seq = session.next_seq();
        let input = self.input.frame(seq, session.my_position(), mouse, captured);
        session.send(ClientMsg::Input(input));
    }

    fn process(&mut self, dt: f64) {
        self.elapsed += dt;
        if let Some(left) = &mut self.quit_in {
            *left -= dt;
            if *left <= 0.0 {
                self.base().get_tree().quit();
            }
            return;
        }
        for action in self.ui().take_actions() {
            self.perform(action);
        }
        if !self.frozen() {
            self.poll(dt);
        }
        self.hotkeys();
        self.update_ui(dt);
        if let (Some((label, logged)), Some(session)) = (&mut self.net_debug, &self.session) {
            let text = session.diagnosis();
            label.set_text(&text);
            if self.elapsed - *logged >= 1.0 {
                *logged = self.elapsed;
                let fps = godot::classes::Engine::singleton().get_frames_per_second();
                godot_print!("[net] {fps} fps; {}", text.replace('\n', "; "));
            }
        }
        self.audio().update(dt);
        if let Some(left) = &mut self.save_in {
            *left -= dt;
            if *left <= 0.0 {
                self.save_settings();
            }
        }
        self.harness();
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        self.input.event(&event);
        crate::ui::set_nav(self.input.device != Device::Mouse);
    }

    fn exit_tree(&mut self) {
        // Says goodbye to the server.
        if let Some(mut session) = self.session.take() {
            session.shut_down();
        }
        if self.save_in.is_some() {
            self.save_settings();
        }
        // Lets go of Godot objects while there still is a Godot.
        self.input.reset_cursor();
        self.ui = None;
        self.audio = None;
        self.arena = None;
        self.net_debug = None;
    }
}

// ---------------------------------------------------------------- arena

impl GameRoot {
    /// Every frame while in a room, with the events that just became visible: drawing, effects,
    /// gameplay sounds, in-game music and the announcer.
    fn update_arena(&mut self, events: &[GameEvent], dt: f64) {
        // A gamepad has a crosshair of its own.
        let aim = self
            .input
            .crosshair()
            .unwrap_or_else(|| self.screen_to_world(self.base().get_global_mouse_position()));
        let aim = (!self.args.autoplay).then_some(aim);
        let Some(session) = &self.session else { return };
        let (Some(view), Some(arena), Some(audio)) =
            (&session.view, &mut self.arena, &mut self.audio)
        else {
            return;
        };
        arena.update(dt, view, &session.frame, events, aim);
        self.cues.update(audio, view, &session.frame, events, dt);
    }

    /// When entering a room (`Welcome`), including after a reconnect, and again if the server had
    /// to resync us.
    fn enter_arena(&mut self) {
        self.leave_arena();
    }

    /// When the room is gone, before the menu appears.
    fn leave_arena(&mut self) {
        if let Some(arena) = &mut self.arena {
            arena.hide();
        }
        self.cues = Cues::default();
    }

    /// How the arena is mapped to the screen, without camera shake.
    fn screen_to_world(&self, at: Vector2) -> Vec2 {
        self.map().map_or(Vec2::ZERO, |m| arena::to_world(m, at))
    }
    fn world_to_screen(&self, at: Vec2) -> Vector2 {
        self.map().map_or(Vector2::ZERO, |m| arena::to_screen(m, at))
    }
    fn map(&self) -> Option<&MapDef> {
        Some(&self.session.as_ref()?.view.as_ref()?.map.def)
    }

    /// Menu music in menus. In a room, `update_arena` decides.
    fn update_music(&mut self) {
        if self.flow.stage() != Stage::Playing {
            self.audio().set_music(Music::Menu);
        }
    }

    fn apply_settings(&mut self) {
        let s = self.ui().ctx.shared.borrow().settings.clone();
        let audio = self.audio();
        for (bus, volume) in [
            (Bus::Master, s.master),
            (Bus::Music, s.music),
            (Bus::Sfx, s.sfx),
            (Bus::Ui, s.sfx),
            (Bus::Voice, s.voice),
        ] {
            audio.set_volume(bus, volume);
        }
        if let Some(arena) = &mut self.arena {
            arena.set_shake(s.shake);
        }
        if let Some(session) = &mut self.session {
            session.predict = s.prediction && !self.args.no_prediction;
        }

        let want = (s.fullscreen, s.vsync);
        if self.window != want {
            if self.window.0 != want.0
                && let Some(mut w) = self.base().get_window()
            {
                let mode =
                    if s.fullscreen { window::Mode::FULLSCREEN } else { window::Mode::WINDOWED };
                w.set_mode(mode);
            }
            if self.window.1 != want.1 {
                use display_server::VSyncMode;
                let mode = if s.vsync { VSyncMode::ENABLED } else { VSyncMode::DISABLED };
                DisplayServer::singleton().window_set_vsync_mode(mode);
            }
            self.window = want;
        }
    }
}

// ---------------------------------------------------------------- flow

impl GameRoot {
    fn ui(&mut self) -> &mut Ui {
        self.ui.as_mut().expect("created in ready")
    }
    fn audio(&mut self) -> &mut Audio {
        self.audio.as_mut().expect("created in ready")
    }

    /// Ends the process, in a moment.
    fn quit(&mut self) {
        if self.quit_in.is_some() {
            return;
        }
        self.quit_in = Some(QUIT_SECONDS);
        if let Some(audio) = &mut self.audio {
            audio.shut_down();
        }
    }

    /// Offline, the world waits while a page is open.
    fn frozen(&mut self) -> bool {
        self.flow.stage() == Stage::Playing && self.flow.offline() && self.ui().page().is_some()
    }

    /// Where to look for rooms: the server that just turned us down, or the configured one.
    fn server(&mut self) -> String {
        let configured = self.ui().ctx.shared.borrow().settings.server.clone();
        let trying = self.flow.stage() == Stage::Lost;
        self.flow.url().filter(|_| trying).map_or(configured, String::from)
    }

    fn start(&mut self, target: Target) {
        self.flow.start(target.clone());
        self.connect(target);
    }

    /// Opens a connection. What comes of it arrives through `poll`.
    fn connect(&mut self, target: Target) {
        self.close_session();
        let hello = |room| {
            let ui = self.ui.as_ref().expect("created in ready");
            let s = &ui.ctx.shared.borrow().settings;
            let name = self.args.name.clone().unwrap_or_else(|| s.name.clone());
            let (look, rejoin) = (s.look, self.flow.rejoin());
            Hello { version: PROTOCOL_VERSION, name, look, room, rejoin, spectate: false }
        };
        let (net, description): (Box<dyn Backend>, _) = match target {
            Target::Offline if let Some(demo) = arena::demo::Demo::from_args() => {
                (Box::new(demo), String::new())
            }
            Target::Offline => {
                let seed = godot::classes::Time::singleton().get_ticks_usec();
                let config = RoomConfig { seed, ..Default::default() };
                (Box::new(Local::new(hello(RoomSelector::Quick), config)), String::new())
            }
            Target::Demo(scenario) => {
                (Box::new(Demo::new(hello(RoomSelector::Quick), scenario)), String::new())
            }
            Target::Server { url, room } => {
                let text = match &room {
                    RoomSelector::Quick => url.clone(),
                    RoomSelector::Code(code) => format!("room {code} on {url}"),
                    RoomSelector::Create { .. } => format!("a new room on {url}"),
                };
                let remote = Box::new(Remote::connect(url, hello(room)));
                let net = match self.args.lag {
                    Some(lag) => Box::new(Laggy::new(remote, lag)),
                    None => remote as Box<dyn Backend>,
                };
                (net, text)
            }
        };
        let mut session = Session::new(net, self.args.autoplay);
        let wanted = self.ui().ctx.shared.borrow().settings.prediction;
        session.predict = wanted && !self.args.no_prediction;
        self.session = Some(session);
        self.ui().ctx.shared.borrow_mut().target = description;
        self.ui().reset(Some(Page::Connecting));
    }

    fn close_session(&mut self) {
        if self.session.take().is_some_and(|s| s.view.is_some()) {
            self.leave_arena();
        }
        self.ui().ctx.shared.borrow_mut().hud = None;
    }

    /// Network, arena and HUD state.
    fn poll(&mut self, dt: f64) {
        let Some(session) = &mut self.session else { return };
        for news in session.poll(dt) {
            match news {
                News::Joined(welcome) => {
                    godot_print!("joined room {} as player {}", welcome.room.code, welcome.you);
                    self.flow.joined(&welcome.room.code, welcome.rejoin);
                    let shared = self.ui().ctx.shared.clone();
                    let hud = &mut shared.borrow_mut().hud;
                    match hud {
                        Some(hud) => hud.resync(&welcome),
                        None => {
                            *hud = Some(HudState::new(&welcome));
                            self.ui().reset(None);
                        }
                    }
                    self.enter_arena();
                }
                News::Snapshot(snapshot) => {
                    if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud {
                        hud.observe(&snapshot);
                    }
                }
                News::Refused(message) => {
                    if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud {
                        hud.toast(ToastKind::Info, None, message);
                    }
                }
                News::Error(code, message) => {
                    godot_print!("server error {code:?}: {message}");
                    self.flow.error(code, &message);
                }
                News::Closed(reason) => {
                    godot_print!("disconnected: {reason}");
                    match self.flow.closed(&reason) {
                        Some(target) => self.connect(target),
                        None => {
                            self.close_session();
                            if let Remedy::EnterCode(_) = self.flow.remedy {
                                self.ui().reset(Some(Page::Menu));
                                self.ui().open(Page::Join);
                            } else {
                                self.ui().reset(Some(Page::Lost));
                            }
                        }
                    }
                    self.update_music();
                    return;
                }
            }
        }

        let Some(session) = &mut self.session else { return };
        let events = session.advance(dt);
        let states: Vec<_> = session.frame.players.iter().map(|p| p.state).collect();
        if session.age > SETTLED {
            self.flow.settled();
        }
        self.update_arena(&events, dt);
        let sounds = {
            let mut shared = self.ui().ctx.shared.borrow_mut();
            let Some(hud) = &mut shared.hud else { return };
            hud.update(dt);
            for event in &events {
                hud.apply(event);
            }
            hud.set_states(states.into_iter());
            std::mem::take(&mut hud.sounds)
        };
        for id in sounds {
            self.audio().play_ui(id);
        }
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::Sound("") => {}
            Action::Sound(id) => self.audio().play_ui(id),
            Action::PlayOffline => self.start(Target::Offline),
            Action::PlayOnline(room) => {
                let url = self.server();
                self.start(Target::Server { url, room });
            }
            Action::Open(page) => self.ui().open(page),
            Action::Back => {
                self.ui().back();
            }
            Action::Retry => {
                if let Some(target) = self.flow.retry() {
                    self.connect(target);
                }
            }
            Action::Leave => {
                self.close_session();
                self.flow.leave();
                self.ui().reset(Some(Page::Menu));
                self.update_music();
            }
            Action::Quit => self.quit(),
            Action::SettingsChanged => {
                self.apply_settings();
                self.save_in = Some(1.0);
            }
            Action::ProfileChanged => self.save_in = Some(1.0),
            Action::Pick(index) => {
                if !self.ui().pick_ready() {
                    return;
                }
                let shared = self.ui().ctx.shared.clone();
                let msg = shared.borrow_mut().hud.as_mut().and_then(|h| h.choose(index));
                self.send(msg);
            }
            Action::SetBotFill(n) => {
                self.send(Some(ClientMsg::SetBotFill(n)));
                // Offline, the world is on hold: show the result anyway.
                let offline = self.flow.offline();
                if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud
                    && offline
                {
                    hud.room.bot_fill = n;
                }
            }
            Action::CopyCode => {
                let shared = self.ui().ctx.shared.clone();
                if let Some(hud) = &shared.borrow().hud {
                    DisplayServer::singleton().clipboard_set(&hud.room.code);
                }
            }
        }
    }

    fn send(&mut self, msg: Option<ClientMsg>) {
        if let (Some(session), Some(msg)) = (&mut self.session, msg) {
            session.send(msg);
        }
    }

    // ------------------------------------------------------------ keys outside of controls

    fn hotkeys(&mut self) {
        let playing = self.flow.stage() == Stage::Playing;
        let page = self.ui().page();
        if page.is_some() {
            // Escape and the B button; Start also closes the pause menu.
            if input::just_pressed("ui_cancel") || (playing && input::just_pressed(input::PAUSE)) {
                if matches!(page, Some(Page::Connecting | Page::Lost)) {
                    self.perform(Action::Leave);
                    self.audio().play_ui("ui_back");
                } else if self.ui().back() {
                    self.audio().play_ui("ui_back");
                }
            }
            return;
        }
        if !playing {
            return;
        }
        if input::just_pressed(input::PAUSE) {
            self.audio().play_ui("ui_click");
            self.ui().open(Page::Pause);
            return;
        }
        let (offered, full) = {
            let shared = self.ui().ctx.shared.clone();
            let shared = shared.borrow();
            let hud = shared.hud.as_ref();
            (hud.is_some_and(|h| h.offer.is_some()), hud.is_some_and(|h| h.picking_fullscreen()))
        };
        if offered {
            let actions: &[&str] = if full { &input::PICKS } else { &input::QUICK_PICKS };
            if let Some(i) = actions.iter().position(|a| input::just_pressed(a)) {
                self.perform(Action::Pick(i));
            }
        } else if let Some(i) = input::EMOTES.iter().position(|a| input::just_pressed(a)) {
            self.send(Some(ClientMsg::Emote(i as u8)));
        }
    }

    // ------------------------------------------------------------ interface

    fn update_ui(&mut self, dt: f64) {
        if self.flow.stage() == Stage::Lost && self.ui().page() == Some(Page::Menu) {
            self.flow.leave(); // by way of the "join" page
        }
        let playing = self.flow.stage() == Stage::Playing;
        // Let something happen first, so that there is something behind the page.
        if playing && self.session.as_ref().is_some_and(|s| s.age > 1.0) {
            self.open_requested_page();
        }
        let captured = self.ui().captures_input();
        self.input.update_cursor(playing && !captured);

        let crosshair = self.input.crosshair().filter(|_| playing && !captured);
        let crosshair = crosshair.map(|at| self.world_to_screen(at));
        let offline = self.flow.offline();
        let ping = self.session.as_ref().and_then(|s| s.ping).filter(|_| !offline);
        let show_board = playing
            && (input::held(input::SCOREBOARD) || self.args.screen == Some(Page::Scoreboard));
        let (stage, reconnecting, reason) =
            (self.flow.stage(), self.flow.reconnecting, self.flow.reason.clone());
        let (dropped, remedy) = (self.flow.dropped, self.flow.remedy.clone());
        let server = self.server();
        let pad = self.input.pad_aim;
        {
            let mut s = self.ui().ctx.shared.borrow_mut();
            s.stage = stage;
            s.reconnecting = reconnecting;
            if stage != Stage::Menu {
                (s.reason, s.dropped) = (reason, dropped);
            }
            s.remedy = remedy;
            s.server = server;
            s.ping = ping.map(|p| p.round() as u32);
            s.offline = offline;
            s.scoreboard = show_board;
            s.crosshair = crosshair;
            s.pad = pad;
        }
        self.ui().update(dt);
    }

    /// `--screen`
    fn open_requested_page(&mut self) {
        match self.screen.take() {
            None | Some(Page::Menu | Page::Scoreboard) => {}
            Some(page) => {
                if page == Page::Lost {
                    let reason = "Cannot reach play.example.com:7777 (nothing is listening there).";
                    let shared = self.ui().ctx.shared.clone();
                    let mut shared = shared.borrow_mut();
                    (shared.reason, shared.dropped) = (reason.into(), true);
                }
                if page == Page::Connecting {
                    self.ui().ctx.shared.borrow_mut().target = "ws://play.example.com:7777".into();
                }
                self.ui().open(page);
            }
        }
    }

    fn save_settings(&mut self) {
        self.save_in = None;
        if self.args.automated() {
            return;
        }
        let text = self.ui().ctx.shared.borrow().settings.to_text();
        if let Err(e) = std::fs::write(settings_path(), text) {
            godot_warn!("cannot save settings: {e}");
        }
    }

    // ------------------------------------------------------------ automation

    /// `--press`, `--shot` and `--quit-after`.
    fn harness(&mut self) {
        while self.args.press.first().is_some_and(|p| self.elapsed >= p.at) {
            input::simulate(&self.args.press.remove(0));
        }
        let mut quit_after = self.args.quit_after;
        if self.args.shot.is_some() && self.elapsed >= self.args.shot_after.unwrap_or(3.0) {
            let path = self.args.shot.take().expect("just checked");
            self.save_screenshot(&path);
            quit_after = quit_after.or(Some(0.0));
            self.args.quit_after = quit_after;
        }
        // Never quit with the screenshot still outstanding.
        if self.args.shot.is_none() && quit_after.is_some_and(|t| self.elapsed >= t) {
            self.quit();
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

fn settings_path() -> String {
    ProjectSettings::singleton().globalize_path(SETTINGS_FILE).to_string()
}

/// Also returns whether they should be saved.
fn load_settings() -> (Settings, bool) {
    // Not having any yet is normal.
    let saved = std::fs::read_to_string(settings_path()).ok();
    let random = RandomState::new().hash_one(0);
    Settings::load(saved.as_deref(), random)
}
