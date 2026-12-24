//! The one node in `main.tscn`. Puts the pieces together, once per frame:
//!
//! ```text
//! interface actions -> flow (what to do next) -> session (network, view of the arena)
//!        session events -> arena effects and sound, HUD state -> interface, drawing
//! ```

use crate::app::{Flow, Plans, Remedy, Stage, Target, Via, sentence};
use crate::arena::{self, Arena};
use crate::args::Args;
use crate::audio::{Audio, Bus, Music};
use crate::career::{Career, Outcome as Feat};
use crate::controls::{Deed, Kind, Source, pad};
use crate::couch::{self, Change, Couch, Device, Outcome, Place, Status};
use crate::cues::Cues;
use crate::editor::{self, Order, Workshop};
use crate::files::Kept;
use crate::input::{self, Cursor, Heard, InputReader, Pressed, Touched};
use crate::net::online::{self, Online, Status as Hosting, Way};
use crate::net::{Backend, Demo, Laggy, LocalRoom, Remote, RoomLister, Scenario};
use crate::session::{News, Session};
use crate::settings::{self, Settings};
use crate::style::finish::{self, Finish};
use crate::tutorial::Wish;
use crate::ui::controls::Capture;
use crate::ui::rules::{self, Form, Purpose};
use crate::ui::state::{BannerKind, HudState, ToastKind};
use crate::ui::{self, Action, Page, SeatView, Ui};
use godot::classes::performance::Monitor;
use godot::classes::{
    CanvasLayer, DisplayServer, INode2D, InputEvent, Label, Node2D, Os, ProjectSettings,
    display_server, window,
};
use godot::global::Error;
use godot::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, RandomState};
use tumblefire_core::Vec2;
use tumblefire_core::protocol::*;
use tumblefire_core::room::{BotSpec, RoomConfig};

const SETTINGS_FILE: &str = "user://settings.cfg";
const STATS_FILE: &str = "user://profile.cfg";
/// A connection that lasted this long was fine.
const SETTLED: f64 = 10.0;
/// Time for the audio thread to let go of everything before the process ends.
const QUIT_SECONDS: f64 = 0.15;
/// Ignore input this long after cards appear: people are still mashing buttons.
const PICK_GRACE: f64 = 0.7;
/// How long to wait for a key or button to bind.
const CAPTURE_SECONDS: f64 = 6.0;

#[derive(GodotClass)]
#[class(base = Node2D)]
pub struct GameRoot {
    args: Args,
    flow: Flow,
    session: Option<Session>,
    /// Who plays on this machine.
    couch: Couch,
    /// Offline, this is where they all are.
    room: Option<LocalRoom>,
    /// The rules of offline games.
    rules: Option<(RoomSettings, Vec<BotSpec>)>,
    plans: Plans,
    /// Games among friends.
    online: Online,
    /// Not there yet: to be entered as soon as it is known where it is.
    heading: Option<Target>,
    /// The game stands still, and somebody has asked the room for something.
    asked: bool,
    /// While the list of rooms is open: the server it is from, and what asks it.
    lister: Option<(String, RoomLister)>,
    /// What the server said before hanging up on somebody.
    errors: BTreeMap<usize, (ErrorCode, String)>,
    input: InputReader,
    /// B or Escape was pressed.
    cancel: bool,
    /// Whether the window was, in the last frame.
    focused: bool,
    /// Pads whose players want to see the scoreboard. (Holding the button means something else.)
    boards: BTreeSet<i32>,
    /// Exists from `ready` on.
    ui: Option<Ui>,
    audio: Option<Audio>,
    arena: Option<Arena>,
    /// Exists from when it is first opened.
    workshop: Option<Workshop>,
    cues: Cues,
    career: Career,
    /// The lesson is being offered.
    inviting: bool,
    /// Seconds until changed settings are written, to where, and what is wrong with that.
    save_in: Option<f64>,
    settings_file: Option<Kept>,
    trouble: Option<String>,
    /// `--screen`, until it has been opened.
    screen: Option<Page>,
    /// Window settings in effect, to only touch what changed.
    window: (bool, bool),
    elapsed: f64,
    /// Seconds until the process ends, once that has been decided.
    quit_in: Option<f64>,
    /// The rules of the last game that friends could join.
    at_home: Option<(RoomSettings, Vec<BotSpec>)>,
    /// The code that has been in the log.
    told: Option<String>,
    /// Over everything, and what was on in the last frame, to notice cuts.
    finish: Option<Finish>,
    /// Where the player is, and whether a round is about to start.
    scene: Option<(Stage, bool)>,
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
            couch: Couch::default(),
            room: None,
            rules: None,
            plans: Plans::default(),
            online: Online::default(),
            heading: None,
            asked: false,
            lister: None,
            errors: BTreeMap::new(),
            input: InputReader::default(),
            cancel: false,
            focused: false,
            boards: BTreeSet::new(),
            ui: None,
            audio: None,
            arena: None,
            workshop: None,
            cues: Cues::default(),
            career: Career::default(),
            inviting: false,
            save_in: None,
            settings_file: None,
            trouble: None,
            screen: None,
            window: (false, true),
            elapsed: 0.0,
            quit_in: None,
            at_home: None,
            told: None,
            finish: None,
            scene: None,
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
        input::set_up();
        let mut settings =
            if args.automated() { Settings::default() } else { self.load_settings() };
        settings.hide_hosting |= args.relay_only;
        settings.hide_joining |= args.relay_only;
        let mut me: Gd<Node> = self.to_gd().upcast();
        self.audio = Some(Audio::new(me.clone()));
        self.arena = Some(Arena::new(me.clone()));
        self.finish = Some(Finish::new(&mut me));
        self.ui = Some(Ui::new(me, settings));
        if let Some(window) = self.base().get_window() {
            // Closing the window goes through `quit`, too.
            self.base().get_tree().set_auto_accept_quit(false);
            let ctx = self.ui().ctx.clone();
            window.signals().close_requested().connect(move || ctx.act(Action::Quit));
        }
        let (career, book) = Career::open(&args, user_path(STATS_FILE));
        let (online, problem) = Online::new();
        self.online = online;
        if let Some(problem) = problem {
            godot_warn!("{problem}");
        }
        if args.automated() {
            godot_print!("{}", self.online.summary());
        }
        for problem in self.trouble.as_deref().into_iter().chain(career.trouble()) {
            godot_warn!("{problem}");
        }
        self.career = career;
        {
            let mut shared = self.ui().ctx.shared.borrow_mut();
            shared.extra.book = book;
            if args.profile.as_deref() == Some("demo") {
                for slot in 0..couch::SEATS {
                    let mut x = 0.43 + slot as f32 * 0.21;
                    let look = shared.extra.book.seats[slot].shuffled(|| {
                        x = (x * 7.3 + 0.31).fract();
                        x
                    });
                    shared.settings.profiles[slot].look = PlayerLook { color: slot as u8, ..look };
                }
            }
            let tab = args.tab.unwrap_or(0);
            let e = &mut shared.extra;
            (e.codex, e.wardrobe, e.profile) = (tab, tab, tab);
        }
        if args.proof.is_some() || args.brand.is_some() {
            self.ui().prove(args.proof.as_deref().unwrap_or("brand"), args.brand.clone());
        }
        self.screen = args.screen.or(args.editor_map.is_some().then_some(Page::Workshop));
        editor::library::init(&maps_dir(&args));
        for n in 0..args.couch.map_or(0, |n| n as i32) {
            self.couch.claim();
            if n > 0 {
                self.input.pretend(n - 1, true);
                self.couch.join(Device::Pad(n - 1));
            }
        }
        self.rules = args.rules.clone();
        self.plans.spectate = args.spectate;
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
        let in_game = matches!(
            self.screen,
            Some(
                Page::Pause
                    | Page::CouchPause
                    | Page::Scoreboard
                    | Page::Graduated
                    | Page::Online
                    | Page::Ending
            )
        );
        // Pages from before a game only take the address.
        let before = matches!(self.screen, Some(Page::Browser | Page::Join));
        if before && let Some(url) = self.args.connect.take() {
            self.ui().ctx.shared.borrow_mut().settings.server = url;
        }
        let start = match &self.args.connect {
            _ if self.args.demo.is_some() => self.args.demo.map(Target::Demo),
            _ if self.args.tutorial => Some(Target::Tutorial),
            _ if self.args.practice => Some(Target::Practice),
            _ if self.args.local => Some(Target::Offline),
            // For when the map is to be played online.
            Some(url) if self.screen == Some(Page::Workshop) => {
                let url = url.clone();
                self.ui().ctx.shared.borrow_mut().settings.server = url;
                None
            }
            Some(url) => Some(Target::Server { via: Via::Address(url.clone()), room }),
            None if let Some(code) = &self.args.join_code => {
                Some(Target::Server { via: Via::Code(code.clone()), room: RoomSelector::Quick })
            }
            None if self.args.host_online => {
                self.host(self.rules.clone());
                return self.update_music();
            }
            None if in_game => Some(Target::Demo(Scenario::Round)),
            None => None,
        };
        match start {
            Some(target) => self.start(target),
            None => {
                let new = !self.ui().ctx.shared.borrow().settings.welcomed;
                if new && !self.args.automated() {
                    self.inviting = true;
                    self.ui().open(Page::Welcome);
                }
                self.open_requested_page();
            }
        }
        self.update_music();
    }

    /// Runs at the simulation rate (60 Hz) regardless of the frame rate.
    fn physics_process(&mut self, _dt: f64) {
        if self.flow.stage() != Stage::Playing || self.frozen() || self.quit_in.is_some() {
            self.input.suspend();
            return;
        }
        let mouse = self.screen_to_world(self.base().get_global_mouse_position());
        let shared = self.ui().ctx.shared.clone();
        let shared = shared.borrow();
        let controls = &shared.settings.controls;
        let ui = self.ui.as_ref().expect("created in ready");
        let Some(session) = &mut self.session else { return };
        if self.args.autoplay {
            return session.autoplay();
        }
        for (slot, seat) in self.couch.seats() {
            if session.id_of(slot).is_none() {
                continue;
            }
            let captured = ui.captures_input(slot);
            let (seq, at) = (session.next_seq(slot), session.position(slot));
            let input = self.input.frame(seat.device, controls, seq, at, mouse, captured);
            session.send(slot, ClientMsg::Input(input));
        }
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
        self.update_online(dt);
        self.update_couch(dt);
        if !self.frozen() {
            self.poll(dt);
        }
        self.hotkeys();
        self.update_ui(dt);
        self.update_finish(dt as f32);
        if let (Some((label, logged)), Some(session)) = (&mut self.net_debug, &self.session) {
            let text = session.diagnosis();
            label.set_text(&text);
            if self.elapsed - *logged >= 1.0 {
                *logged = self.elapsed;
                let monitor = |m| godot::classes::Performance::singleton().get_monitor(m);
                godot_print!(
                    "[net] {} fps, {:.0} ms of work, {} draw calls, {} triangles, {} pictures so far; {}",
                    monitor(Monitor::TIME_FPS),
                    monitor(Monitor::TIME_PROCESS) * 1000.0,
                    monitor(Monitor::RENDER_TOTAL_DRAW_CALLS_IN_FRAME),
                    monitor(Monitor::RENDER_TOTAL_PRIMITIVES_IN_FRAME),
                    finish::pictures(),
                    text.replace('\n', "; ")
                );
            }
        }
        self.audio().update(dt);
        if let Some(left) = &mut self.save_in {
            *left -= dt;
            if *left <= 0.0 {
                self.save_settings();
            }
        }
        self.input.end_frame();
        let focused = self.base().get_window().is_some_and(|w| w.has_focus());
        if self.focused && !focused {
            self.input.let_go();
        }
        self.focused = focused;
        self.cancel = false;
        self.harness();
    }

    /// Sees everything before the interface does, and decides whether that gets it.
    fn input(&mut self, event: Gd<InputEvent>) {
        if self.ui.is_none() {
            return;
        }
        let taken = match &mut self.workshop {
            Some(w) if w.is_open() => w.input(&event),
            _ => self.hear(&event),
        };
        if !taken {
            return;
        }
        if let Some(mut viewport) = self.base().get_viewport() {
            viewport.set_input_as_handled();
        }
    }

    fn exit_tree(&mut self) {
        // Closing the window is one way to leave a match.
        self.walk_out(None);
        // Says goodbye to the server.
        if let Some(mut session) = self.session.take() {
            session.shut_down();
        }
        // After that, for which it is still needed.
        self.online.shut_down();
        if self.save_in.is_some() {
            self.save_settings();
        }
        if let Some(ui) = &self.ui {
            self.career.save_now(&ui.ctx.shared.borrow());
        }
        // Lets go of Godot objects while there still is a Godot.
        self.input.reset_cursor();
        self.ui = None;
        self.audio = None;
        self.arena = None;
        self.finish = None;
        finish::release();
        crate::ui::kit::release();
        if let Some(mut workshop) = self.workshop.take() {
            workshop.shut_down();
        }
        self.net_debug = None;
    }
}

// ---------------------------------------------------------------- arena

impl GameRoot {
    /// Every frame while in a room, with the events that just became visible: drawing, effects,
    /// gameplay sounds and in-game music.
    fn update_arena(&mut self, events: &[GameEvent], dt: f64) {
        let mouse = self.screen_to_world(self.base().get_global_mouse_position());
        let Some(session) = &self.session else { return };
        let (Some(view), Some(arena), Some(audio)) =
            (&session.view, &mut self.arena, &mut self.audio)
        else {
            return;
        };
        let (mut aims, mut seats) = (vec![], vec![]);
        for (slot, seat) in self.couch.seats() {
            let Some(id) = session.id_of(slot) else { continue };
            seats.push((id, slot));
            if !self.args.autoplay {
                // A gamepad has a crosshair of its own.
                aims.push((id, self.input.aim(seat.device).unwrap_or(mouse)));
            }
        }
        arena.update(dt, view, &session.frame, events, &aims, &seats);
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

    /// Only what is worth it damages the picture: hard hits, cuts, and sudden death.
    fn update_finish(&mut self, dt: f32) {
        let stage = self.flow.stage();
        let phase = self.ui().ctx.shared.borrow().hud.as_ref().map(|h| h.phase.phase);
        let scene = (stage, phase == Some(Phase::Countdown));
        // Into the game, out of it, and onto the next map.
        let cut = self
            .scene
            .replace(scene)
            .is_some_and(|(before, counting)| before != stage || (!counting && scene.1));
        // Nothing damages what somebody is reading.
        let playing = stage == Stage::Playing
            && self.ui().page().is_none()
            && !self.ui().ctx.shared.borrow().scoreboard
            && !matches!(phase, Some(Phase::CardPick | Phase::MatchEnd));
        let trauma = self.arena.as_ref().filter(|_| playing).map_or(0.0, Arena::trauma);
        let doom =
            playing && self.ui().ctx.shared.borrow().hud.as_ref().is_some_and(|h| h.sudden_death);
        // Nor what people here have to keep an eye on: their blobs with the names above.
        let mut keep: Vec<(f32, f32)> = vec![];
        let shared = self.ui().ctx.shared.clone();
        if let Some(hud) = &shared.borrow().hud {
            let part = |from: f32, to: f32| (from / ui::kit::H, to / ui::kit::H);
            let own = hud.locals.iter().filter_map(|l| hud.states.get(&l.id));
            keep.extend(own.filter(|p| p.alive()).map(|p| {
                let y = self.world_to_screen(p.pos.get()).y;
                part(y - 105.0, y + 55.0)
            }));
            if hud.banner.as_ref().is_some_and(|b| b.kind == BannerKind::SuddenDeath) {
                keep.push(part(150.0, 320.0));
            }
            // Who has the hill, and for how long.
            if matches!(hud.objective, Objective::Hill { .. }) {
                keep.push(part(170.0, 230.0));
            }
            // Cards to choose from, and votes.
            let couch = hud.couch();
            if hud.locals.iter().any(|l| l.offer.is_some()) {
                keep.push(if couch { part(680.0, 985.0) } else { part(435.0, 895.0) });
            }
            if hud.social.vote.is_some() {
                keep.push(if couch { part(355.0, 670.0) } else { part(420.0, 595.0) });
            }
        }
        if let Some(finish) = &mut self.finish {
            finish.update(dt, trauma, cut, doom, &keep);
        }
    }

    fn apply_settings(&mut self) {
        let s = self.ui().ctx.shared.borrow().settings.clone();
        let audio = self.audio();
        for (bus, volume) in
            [(Bus::Master, s.master), (Bus::Music, s.music), (Bus::Sfx, s.sfx), (Bus::Ui, s.sfx)]
        {
            audio.set_volume(bus, volume);
        }
        if let Some(arena) = &mut self.arena {
            arena.set_shake(s.shake);
        }
        finish::set_calm(s.calm);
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
        if self.flow.via() == Some(&Via::Home) {
            // They have a little more time to hear about it.
            self.online.leave();
        }
        if let Some(audio) = &mut self.audio {
            audio.shut_down();
        }
    }

    /// Offline, the world waits while a page is open.
    /// Unless that is only the business of one of several people.
    fn frozen(&mut self) -> bool {
        self.flow.stage() == Stage::Playing && self.flow.offline() && self.ui().covers()
    }

    /// Where to look for rooms: the server that just turned us down, or the configured one.
    fn server(&mut self) -> String {
        let configured = self.ui().ctx.shared.borrow().settings.server.clone();
        let trying = self.flow.stage() == Stage::Lost;
        self.flow.url().filter(|_| trying).map_or(configured, String::from)
    }

    /// Starts a game here that friends can join.
    fn host(&mut self, rules: Option<(RoomSettings, Vec<BotSpec>)>) {
        let settings = self.ui().ctx.shared.borrow().settings.clone();
        if let Err(why) = self.online.open(&settings) {
            let shared = self.ui().ctx.shared.clone();
            let new = || (RoomConfig::default().initial_settings(), vec![]);
            let (settings, bots) = rules.unwrap_or_else(new);
            let mut form = Form::new(Purpose::Home, settings, bots);
            form.refused(&why);
            shared.borrow_mut().form = Some(form);
            return self.ui().open(Page::Lobby);
        }
        self.plans.spectate = self.args.spectate;
        self.plans.founding =
            rules.map(|(rules, bots)| (RoomSettings { public: false, ..rules }, bots));
        self.plans.hosting = None;
        self.start(Target::Server { via: Via::Home, room: RoomSelector::Create { private: true } });
    }

    fn start(&mut self, target: Target) {
        // From another game, perhaps.
        self.walk_out(None);
        self.plans.heading_for(&target);
        self.flow.start(target.clone());
        let shared = self.ui().ctx.shared.clone();
        self.flow.choose(&shared.borrow().settings);
        self.connect(target);
    }

    /// Finds the way there, which for a friend's game takes a while.
    fn connect(&mut self, target: Target) {
        self.close_session();
        let description = match &target {
            Target::Server { via: Via::Home, .. } => "your own game".into(),
            Target::Server { via: Via::Code(_), .. } => "a friend's game".into(),
            Target::Server { via: Via::Address(url), room } => match room {
                RoomSelector::Quick => url.clone(),
                RoomSelector::Code(code) => format!("room {code} on {url}"),
                RoomSelector::Create { .. } => format!("a new room on {url}"),
            },
            _ => String::new(),
        };
        self.ui().ctx.shared.borrow_mut().target = description;
        self.ui().reset(Some(Page::Connecting));
        let via = match &target {
            Target::Server { via, .. } => Some(via),
            _ => None,
        };
        self.online.head_for(via, self.flow.hides(), self.flow.reconnecting);
        let first = self.couch.first();
        self.couch.set_status(first, Status::Connecting);
        match via.map(|via| self.online.way(via)) {
            None | Some(Way::Open(_)) => self.enter(target),
            Some(_) => self.heading = Some(target),
        }
    }

    /// Once we know where a friend's game is, or that there is none.
    fn update_online(&mut self, dt: f64) {
        let news = self.online.update(dt);
        match news {
            Some(online::News::Closed) => {
                if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud {
                    let text = "The door is closed now, or they could come right back";
                    hud.toast(ToastKind::Info, None, text);
                }
            }
            Some(online::News::Stopped) if self.flow.via() == Some(&Via::Home) => {
                let Way::Shut(why) = self.online.way(&Via::Home) else { return };
                self.flow.cut_off(&why);
                self.disconnected("");
            }
            Some(online::News::Stopped) | None => {}
        }
        if let Some(Target::Server { via, .. }) = &self.heading {
            match self.online.way(via) {
                Way::Wait => {}
                Way::Open(_) => {
                    let target = self.heading.take().expect("just looked");
                    self.enter(target);
                }
                Way::Shut(_) | Way::Wrong(_) | Way::Removed(_) => self.disconnected(""),
            }
        }
        if self.args.host_online && self.args.automated() {
            let code = self.online.view().code.clone();
            if code.is_some() && self.told != code {
                godot_print!("[online] the code is {}", code.as_deref().unwrap_or_default());
                self.told = code;
            }
        }
        let (pretended, via) = (self.args.online.clone(), self.flow.via().cloned());
        let kept = self.flow.kept();
        let mut s = self.ui.as_ref().expect("created in ready").ctx.shared.borrow_mut();
        let view = pretended.as_ref().unwrap_or(self.online.view());
        if s.online != *view {
            s.online = view.clone();
        }
        (s.via, s.kept) = (via, kept);
    }

    /// Opens a connection for the first player; the others follow as soon as it is clear where to.
    /// What comes of it arrives through `poll`.
    fn enter(&mut self, target: Target) {
        let seed = godot::classes::Time::singleton().get_ticks_usec();
        let special = self.career.prepare(&target, seed);
        let here = self.couch.count() as u8;
        let config = target.room(special, self.rules.as_ref(), here, seed);
        self.room = Some(LocalRoom::new(config));
        // Before anybody shows their ticket there.
        let via = self.flow.via();
        let host = via.and_then(|via| self.online.host(via));
        let hides = via.is_some_and(|via| self.online.hides_everyone(via));
        self.flow.arrived(host, hides);
        let first = self.couch.first();
        let Some(net) = self.backend(first, &target) else { return self.disconnected("") };
        let mut session = Session::new(first, net, self.args.autoplay);
        let wanted = self.ui().ctx.shared.borrow().settings.prediction;
        session.predict = wanted && !self.args.no_prediction && target != Target::Practice;
        self.session = Some(session);
    }

    /// `None` if the room in this process is full, or there is no way to the one that is not.
    fn backend(&self, slot: usize, target: &Target) -> Option<Box<dyn Backend>> {
        let hello = |room| {
            let ui = self.ui.as_ref().expect("created in ready");
            let shared = ui.ctx.shared.borrow();
            let profile = shared.settings.profiles[slot].clone();
            // Only what has been unlocked.
            let look = shared.extra.book.seats[slot].dress(profile.look);
            let name = self.args.name.clone().filter(|_| slot == self.couch.first());
            Hello {
                version: PROTOCOL_VERSION,
                name: name.unwrap_or(profile.name),
                look,
                room,
                rejoin: self.flow.rejoin(slot),
                spectate: self.plans.watches(slot),
            }
        };
        Some(match target {
            Target::Offline if let Some(demo) = arena::demo::Demo::from_args() => Box::new(demo),
            Target::Offline | Target::Map { .. } | Target::Tutorial => {
                Box::new(self.room.as_ref()?.join(hello(RoomSelector::Quick))?)
            }
            Target::Practice => {
                Box::new(self.career.range.as_ref()?.join(hello(RoomSelector::Quick))?)
            }
            Target::Demo(scenario) => Box::new(Demo::new(hello(RoomSelector::Quick), *scenario)),
            Target::Server { via, room } => {
                let Way::Open(url) = self.online.way(via) else { return None };
                let remote = Box::new(Remote::connect(url, hello(room.clone())));
                match self.args.lag {
                    Some(lag) => Box::new(Laggy::new(remote, lag)),
                    None => remote,
                }
            }
        })
    }

    /// Somebody leaves the game they are in, or all of them do, because they want to.
    fn walk_out(&mut self, slot: Option<usize>) {
        self.keep_muted();
        if let Some(ui) = &self.ui {
            self.career.walk_out(&mut ui.ctx.shared.borrow_mut(), slot);
        }
    }

    /// Call while we still are in the room.
    fn keep_muted(&mut self) {
        if let Some(ui) = &self.ui
            && let Some(hud) = &ui.ctx.shared.borrow().hud
        {
            self.flow.keep_muted(hud.social.muted.clone());
        }
    }

    fn close_session(&mut self) {
        if self.session.take().is_some_and(|s| s.view.is_some()) {
            self.leave_arena();
        }
        self.room = None;
        self.heading = None;
        self.career.leave();
        self.errors.clear();
        self.boards.clear();
        self.couch.disconnect();
        let mut shared = self.ui().ctx.shared.borrow_mut();
        (shared.hud, shared.owner) = (None, None);
        let e = &mut shared.extra;
        (e.coach, e.range) = (None, None);
        e.summaries.clear();
        (shared.hud, shared.owner, shared.on_menu) = (None, None, None);
        shared.form = None;
    }

    /// Everybody's connection is gone.
    fn disconnected(&mut self, reason: &str) {
        self.keep_muted();
        if let Some((_, (code, message))) = self.errors.pop_last() {
            self.flow.error(code, &message);
        }
        // Whatever went wrong between us, this is why.
        match self.flow.via().map(|via| self.online.way(via)) {
            Some(Way::Shut(why)) => self.flow.cut_off(&why),
            Some(Way::Wrong(why)) => self.flow.wrong_code(&why),
            Some(Way::Removed(why)) => self.flow.removed(&why),
            _ => {}
        }
        match self.flow.closed(reason) {
            Some(target) => self.connect(target),
            None => {
                self.close_session();
                self.online.leave();
                if let Remedy::EnterCode(_) = self.flow.remedy {
                    let friend = matches!(self.flow.via(), Some(Via::Code(_)));
                    self.ui().reset(Some(Page::Menu));
                    self.ui().open(if friend { Page::Friend } else { Page::Join });
                } else {
                    self.ui().reset(Some(Page::Lost));
                }
            }
        }
        self.update_music();
    }

    /// The host is in: now friends may come.
    fn announce(&mut self) {
        if self.flow.via() != Some(&Via::Home) {
            return;
        }
        let new = self.online.view().status == Hosting::Starting;
        self.online.announce();
        if new && !self.args.host_online {
            self.ui().open(Page::Online);
        }
    }

    /// Keeps the HUD informed about who plays here.
    fn update_locals(&mut self) {
        let Some(session) = &self.session else { return };
        let ids: Vec<_> = session.links().filter_map(|l| Some((l.slot, l.you?))).collect();
        if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud {
            hud.set_locals(ids.into_iter());
        }
    }

    /// Network, arena and HUD state.
    fn poll(&mut self, dt: f64) {
        let Some(session) = &mut self.session else { return };
        for (slot, news) in session.poll(dt) {
            match news {
                News::Joined { welcome, fresh } => {
                    godot_print!(
                        "joined room {} as player {} (P{})",
                        welcome.room.code,
                        welcome.you,
                        slot + 1
                    );
                    self.flow.joined(slot, &welcome.room.code, welcome.rejoin);
                    self.couch.set_status(slot, Status::In);
                    self.errors.remove(&slot);
                    self.career.welcome(slot, &welcome, fresh);
                    if fresh {
                        let shared = self.ui().ctx.shared.clone();
                        let hud = &mut shared.borrow_mut().hud;
                        match hud {
                            Some(hud) => hud.resync(&welcome),
                            None => {
                                let mut new = HudState::new(slot, &welcome);
                                new.mute(self.flow.muted());
                                *hud = Some(new);
                                self.ui().reset(None);
                            }
                        }
                        self.enter_arena();
                    }
                    self.update_locals();
                    if fresh {
                        self.prepare_room(slot, &welcome);
                        self.announce();
                    }
                    if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud {
                        hud.doubt(welcome.you);
                    }
                    self.found(slot);
                    // Offline there is nobody to say it to beforehand.
                    if self.plans.watches(slot) && self.flow.offline() {
                        self.tell(Some(slot), ClientMsg::SetSpectating(true));
                    }
                }
                News::Snapshot(snapshot) => {
                    if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud {
                        hud.observe(&snapshot);
                    }
                }
                News::Refused(message) => self.refused(Some(slot), &message),
                News::Error(code, message) => {
                    godot_print!("server error for P{}: {code:?}: {message}", slot + 1);
                    self.errors.insert(slot, (code, message));
                }
                News::Closed(reason) => {
                    godot_print!("P{} disconnected: {reason}", slot + 1);
                    if self.session.as_ref().is_some_and(|s| s.is_in()) {
                        let why = self.errors.remove(&slot);
                        self.couch.dropped(slot, why.as_ref().map(|(code, why)| (*code, &**why)));
                        self.update_locals();
                    } else {
                        return self.disconnected(&reason);
                    }
                }
            }
        }

        let Some(session) = &mut self.session else { return };
        let mut events = session.advance(dt);
        let private = session.take_private();
        let states: Vec<_> = session.frame.players.iter().map(|p| p.state).collect();
        if session.age > SETTLED {
            self.flow.settled();
        }
        let mut heard = vec![];
        let sounds = {
            let ui = self.ui.as_ref().expect("created in ready");
            let mut shared = ui.ctx.shared.borrow_mut();
            let Some(hud) = &mut shared.hud else { return };
            hud.update(dt);
            for event in &events {
                hud.apply(event);
                if let &GameEvent::Chat { id, preset } = event
                    && !hud.social.is_muted(id)
                {
                    heard.extend(CHAT_PRESETS.get(preset as usize).map(|line| (id, *line)));
                }
            }
            for (slot, event) in &private {
                hud.apply_private(*slot, event);
            }
            hud.set_states(states.into_iter());
            for (slot, watches) in hud.intentions() {
                self.plans.saw(slot, watches);
            }
            std::mem::take(&mut hud.sounds)
        };
        let feats = {
            let shared = self.ui().ctx.shared.clone();
            let mut shared = shared.borrow_mut();
            let session = self.session.as_ref().expect("still there");
            self.career.observe(&mut shared, session, &events, &private, dt)
        };
        for feat in feats {
            match feat {
                Feat::Sound(id) => self.audio().play_ui(id),
                Feat::Wish(Wish::Opponent) => {
                    let host = self.ui().ctx.shared.borrow().hud.as_ref().and_then(|h| h.hosting());
                    let level = BotLevel::Beginner;
                    self.send(host.unwrap_or(0), Some(ClientMsg::AddBot { level, team: None }));
                }
                Feat::Wish(Wish::Finish(_)) => self.ui().open(Page::Graduated),
            }
        }
        events.extend(private.into_iter().map(|e| e.1));
        self.update_arena(&events, dt);
        for (id, line) in heard {
            if let Some(arena) = &mut self.arena {
                arena.say(id, line);
            }
        }
        // The same thing happening to several people is not louder.
        let mut played = BTreeSet::new();
        for id in sounds.into_iter().filter(|s| played.insert(*s)) {
            self.audio().play_ui(id);
        }
    }

    // ------------------------------------------------------------ the couch

    /// Where a press ends up.
    fn place(&mut self) -> Place {
        let picking =
            |s: &ui::Shared| s.hud.as_ref().is_some_and(|h| !h.couch() && h.picking_fullscreen());
        if self.flow.stage() != Stage::Playing {
            Place::Menu
        } else if self.ui().page().is_some() || picking(&self.ui().ctx.shared.borrow()) {
            Place::Page
        } else {
            Place::Fight
        }
    }

    /// Takes note of something that was pressed or moved. Returns whether to keep it from the
    /// interface.
    fn hear(&mut self, event: &Gd<InputEvent>) -> bool {
        let swap = self.ui().ctx.shared.borrow().settings.controls.swap_sticks;
        let Some(heard) = self.input.event(event, swap) else { return false };
        if self.capture(&heard) {
            return true;
        }
        let place = self.place();
        if let Device::Pad(_) = heard.device
            && !self.input.held_source(heard.device, Source::Button(pad::BACK))
        {
            self.couch.hold(heard.device, false);
        }
        let outcome = heard.meaning().map(|m| self.couch.press(heard.device, m, place));
        match outcome {
            Some(Outcome::Joined(slot)) => {
                self.audio().play_ui("player_join");
                self.ui().ctx.shared.borrow_mut().selected = slot;
                return true;
            }
            Some(Outcome::Took(_) | Outcome::Again(_)) => {
                self.input.touched = heard.touched;
                self.audio().play_ui("ui_click");
                return true;
            }
            Some(Outcome::Full) => {
                if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud {
                    hud.toast(ToastKind::Info, None, "This couch is full");
                }
                return true;
            }
            Some(Outcome::Ignore) => {
                // Whatever happens, Escape gets one out of here.
                if heard.pressed == Some(Source::Key(crate::controls::ESCAPE))
                    && self.flow.stage() == Stage::Playing
                {
                    self.open_pause(None);
                }
                return true;
            }
            Some(Outcome::Use) | None => {}
        }
        let Some(slot) = self.couch.slot_of(heard.device) else {
            // Somebody else's pad; but the mouse can always be used.
            if heard.device != Device::Keyboard {
                return true;
            }
            self.input.touched = heard.touched;
            ui::set_nav(heard.touched != Touched::Mouse);
            self.cancel |= heard.cancel;
            return false;
        };
        if heard.pressed == Some(Source::Button(pad::BACK)) {
            self.couch.hold(heard.device, true);
        }
        let owner = self.ui().ctx.shared.borrow().owner;
        if self.ui().page().is_some() && owner.is_none_or(|o| o == slot) {
            let turn = match heard.pressed {
                Some(Source::Button(pad::LB)) => -1,
                Some(Source::Button(pad::RB)) => 1,
                _ => 0,
            };
            self.ui().ctx.shared.borrow_mut().extra.turn += turn;
        }
        if owner.is_some_and(|o| o != slot) {
            return true; // It is not their menu.
        }
        self.input.touched = heard.touched;
        ui::set_nav(heard.touched != Touched::Mouse);
        self.cancel |= heard.cancel;
        let shuffle = heard.pressed == Some(Source::Button(pad::Y));
        if shuffle && self.ui().page() == Some(Page::Menu) {
            let shared = self.ui().ctx.shared.clone();
            ui::shuffle(&mut shared.borrow_mut(), slot);
            self.perform(Action::Sound("ui_click"));
            self.perform(Action::ProfileChanged);
        }
        false
    }

    /// Devices, and connections for whoever has none yet.
    fn update_couch(&mut self, dt: f64) {
        let input = &self.input;
        // Those who go because of that did not mean to.
        let lost: Vec<_> =
            self.couch.seats().filter(|(_, s)| s.lost.is_some()).map(|s| s.0).collect();
        for change in self.couch.update(dt, |n| input.connected(n)) {
            match change {
                Change::Lost(slot) => {
                    godot_print!("P{} has lost their controller", slot + 1);
                    self.audio().play_ui("player_leave");
                    if self.couch.solo() && self.place() == Place::Fight {
                        self.open_pause(None);
                    }
                }
                Change::Found(_) => self.audio().play_ui("player_join"),
                Change::Left(slot) => self.gone(slot, !lost.contains(&slot)),
            }
        }
        let mut shared = self.ui.as_ref().expect("created in ready").ctx.shared.borrow_mut();
        if self.couch.seat(shared.selected).is_none() {
            shared.selected = self.couch.first();
        }
        if self.couch.solo() || shared.owner.is_some_and(|o| self.couch.seat(o).is_none()) {
            shared.owner = None;
        }
        drop(shared);

        // The others follow the first one.
        let scripted = arena::demo::Demo::from_args().is_some();
        let target = self.flow.target().filter(|t| !scripted && !matches!(t, Target::Demo(_)));
        let Some(target) = target.filter(|_| self.flow.stage() == Stage::Playing).cloned() else {
            return;
        };
        for slot in self.couch.waiting() {
            let net = self.backend(slot, &target);
            let (Some(session), Some(net)) = (&mut self.session, net) else {
                let full = self.flow.offline().then_some((ErrorCode::RoomFull, ""));
                self.couch.dropped(slot, full);
                continue;
            };
            session.add(slot, net, self.args.autoplay);
            self.couch.set_status(slot, Status::Connecting);
        }
    }

    /// Somebody has got up from the couch, because they wanted to or not.
    fn gone(&mut self, slot: usize, wanted: bool) {
        godot_print!("P{} has left the couch", slot + 1);
        self.errors.remove(&slot);
        self.plans.left(slot);
        if wanted {
            self.walk_out(Some(slot));
        }
        if self.flow.stage() != Stage::Playing {
            self.audio().play_ui("player_leave");
            // The one everybody was waiting for.
            if self.flow.stage() == Stage::Connecting
                && let Some(target) = self.flow.target().cloned()
            {
                self.connect(target);
            }
            return;
        }
        if self.ui().ctx.shared.borrow().owner == Some(slot) {
            self.ui().reset(None);
        }
        let Some(session) = &mut self.session else { return };
        session.remove(slot);
        if session.is_in() {
            self.update_locals();
        } else {
            self.disconnected("The connection was lost");
        }
    }

    fn open_pause(&mut self, slot: Option<usize>) {
        if self.flow.testing() {
            return self.perform(Action::Leave);
        }
        self.audio().play_ui("ui_click");
        let couch = !self.couch.solo();
        self.ui().ctx.shared.borrow_mut().owner = slot.filter(|_| couch);
        let small = couch && slot.is_some();
        if self.career.range.is_some() {
            // One page for all, where everybody can change their own things.
            self.ui().ctx.shared.borrow_mut().owner = None;
            if let Some(slot) = slot {
                self.ui().ctx.shared.borrow_mut().selected = slot;
            }
            return self.ui().open(Page::Range);
        }
        self.ui().open(if small { Page::CouchPause } else { Page::Pause });
    }

    // ------------------------------------------------------------ changing controls

    /// While somebody is choosing a key, that gets all of them. Returns whether it was for that.
    fn capture(&mut self, heard: &Heard) -> bool {
        let shared = self.ui().ctx.shared.clone();
        let mut s = shared.borrow_mut();
        let Some(capture) = s.capture.as_mut().filter(|c| c.conflict.is_none()) else {
            return false;
        };
        let Some(source) = heard.pressed else { return true };
        let (kind, deed, place) = (capture.kind, capture.deed, capture.place);
        let choice = match source {
            Source::Key(crate::controls::ESCAPE) => {
                // It can be what one wants, for pausing; that is what it does anyway.
                s.capture = None;
                drop(s);
                self.audio().play_ui("ui_back");
                return true;
            }
            Source::Key(crate::controls::DELETE) => None,
            // Aiming is not a button.
            Source::Axis(2..=3, _) => return true,
            _ if source.kind() == kind => Some(source),
            _ => return true,
        };
        let conflict = choice
            .and_then(|c| s.settings.controls.conflict(kind, deed, c).map(|other| (c, other.deed)));
        if conflict.is_some() {
            s.capture.as_mut().expect("just looked").conflict = conflict;
            return true;
        }
        s.settings.controls.bind(kind, deed, place, choice);
        s.capture = None;
        drop(s);
        self.perform(Action::Sound("ui_click"));
        self.perform(Action::SettingsChanged);
        true
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::Sound("") => {}
            Action::Sound(id) => self.audio().play_ui(id),
            Action::Tutorial => self.start(Target::Tutorial),
            Action::Practice => self.start(Target::Practice),
            Action::Range(order) => {
                if let Some(range) = &self.career.range {
                    range.order(order);
                    // The world is on hold, but this should be seen.
                    for _ in 0..3 {
                        self.poll(0.03);
                    }
                }
            }
            Action::ResetStats => {
                let shared = self.ui().ctx.shared.clone();
                let mut s = shared.borrow_mut();
                let who = s.selected;
                s.extra.notice = self.career.reset(&mut s.extra.book.seats[who]);
            }
            Action::ExportStats => {
                let shared = self.ui().ctx.shared.clone();
                let mut s = shared.borrow_mut();
                s.extra.notice = self.career.export(&s.extra.book, &copy_path());
            }
            Action::ImportStats => {
                let shared = self.ui().ctx.shared.clone();
                let mut s = shared.borrow_mut();
                let extra = &mut s.extra;
                extra.notice = self.career.import(&mut extra.book, &copy_path());
            }
            Action::PlayOnline(room) => {
                self.plans.spectate = false;
                let via = Via::Address(self.server());
                self.start(Target::Server { via, room });
            }
            Action::Watch(room) => {
                self.plans.spectate = true;
                let via = Via::Address(self.server());
                self.start(Target::Server { via, room });
            }
            Action::JoinFriend { code, watch } => {
                self.plans.spectate = watch;
                let (via, room) = (Via::Code(code), RoomSelector::Quick);
                self.start(Target::Server { via, room });
            }
            Action::TypeFriend(text) => {
                self.ui().ctx.shared.borrow_mut().typed = online::tidy(&text);
                self.ui().back();
                self.ui().open(Page::Friend);
            }
            Action::Announce => self.online.announce(),
            Action::Door(open) => self.online.set_open(open),
            Action::NewCode => self.online.new_code(),
            Action::StopHiding => {
                if self.online.stop_hiding() {
                    self.ui().ctx.shared.borrow_mut().settings.hide_hosting = false;
                    self.save_in = Some(1.0);
                }
            }
            Action::Setup(purpose) => self.open_lobby(purpose),
            Action::Start => self.start_as_decided(),
            Action::Send(slot, msg) => self.tell(slot, msg),
            Action::Mute(id) => {
                if let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud {
                    let who = hud.who(id);
                    hud.social.toggle_mute(who);
                }
            }
            Action::Open(page) => self.ui().open(page),
            Action::Back => {
                self.ui().back();
            }
            Action::Resume => self.ui().resume(),
            Action::Retry => {
                if let Some(target) = self.flow.retry() {
                    self.connect(target);
                }
            }
            Action::Leave
                if self.flow.stage() == Stage::Playing
                    && ui::online::left_behind(&self.ui().ctx.shared.borrow()) > 0 =>
            {
                self.ui().open(Page::Ending);
            }
            Action::Leave | Action::LeaveAnyway => {
                self.walk_out(None);
                self.close_session();
                self.online.leave();
                self.flow.leave();
                self.ui().reset(Some(Page::Menu));
                self.plans.hosting = None;
                if std::mem::take(&mut self.plans.from_workshop) {
                    self.ui().open(Page::Workshop);
                }
                self.update_music();
            }
            Action::Quit => self.quit(),
            Action::SettingsChanged => {
                self.apply_settings();
                self.save_in = Some(1.0);
            }
            Action::ProfileChanged => self.save_in = Some(1.0),
            Action::Pick(index) => {
                if self.ui().pick_ready() {
                    self.pick(self.couch.first(), index);
                }
            }
            Action::Seat(slot) => {
                if self.couch.seat(slot).is_some() {
                    self.ui().ctx.shared.borrow_mut().selected = slot;
                } else if let Some(slot) = self.couch.add_keyboard() {
                    self.audio().play_ui("player_join");
                    self.ui().ctx.shared.borrow_mut().selected = slot;
                }
            }
            Action::DropOut(slot) => {
                if self.couch.leave(slot) {
                    self.gone(slot, true);
                }
            }
            Action::Rebind(kind, deed, place) => {
                let capture = Capture { kind, deed, place, age: 0.0, conflict: None };
                self.ui().ctx.shared.borrow_mut().capture = Some(capture);
            }
            Action::AnswerRebind(swap) => {
                let shared = self.ui().ctx.shared.clone();
                let mut s = shared.borrow_mut();
                if let Some(c) = s.capture.take()
                    && let Some((source, _)) = c.conflict
                    && swap
                {
                    s.settings.controls.bind(c.kind, c.deed, c.place, Some(source));
                    drop(s);
                    self.perform(Action::SettingsChanged);
                }
            }
            Action::ResetControls(kind) => {
                self.ui().ctx.shared.borrow_mut().settings.controls.reset(kind);
                self.ui().refresh();
                self.perform(Action::SettingsChanged);
            }
            Action::CopyCode => {
                let shared = self.ui().ctx.shared.clone();
                let code = shared.borrow().code_to_share();
                if let Some(code) = code {
                    DisplayServer::singleton().clipboard_set(&code);
                }
            }
        }
    }

    fn send(&mut self, slot: usize, msg: Option<ClientMsg>) {
        if let (Some(session), Some(msg)) = (&mut self.session, msg) {
            session.send(slot, msg);
        }
    }

    /// Tells the room something for the person on this seat, or for the host, or for whoever has
    /// the page open.
    fn tell(&mut self, slot: Option<usize>, msg: ClientMsg) {
        let first = self.couch.first();
        let slot = {
            let shared = self.ui().ctx.shared.clone();
            let mut s = shared.borrow_mut();
            let owner = s.owner;
            let hud = s.hud.as_mut();
            let host = hud.as_ref().and_then(|h| h.hosting());
            let slot = slot.or(host).or(owner).unwrap_or(first);
            if let (Some(hud), ClientMsg::SetSpectating(watch)) = (hud, &msg) {
                hud.wish(slot, *watch);
            }
            slot
        };
        self.send(slot, Some(msg));
        self.asked = true;
    }

    /// The room did not like something that this seat has asked for.
    fn refused(&mut self, slot: Option<usize>, why: &str) {
        let covered = self.ui().page() == Some(Page::Lobby);
        let mut s = self.ui().ctx.shared.borrow_mut();
        let s = &mut *s;
        if let (Some(hud), Some(slot)) = (&mut s.hud, slot) {
            hud.refused(slot);
        }
        match (&mut s.form, &mut s.hud) {
            (Some(form), _) if covered => form.refused(why),
            (_, Some(hud)) => hud.toast(ToastKind::Info, None, sentence(why)),
            _ => {}
        }
    }

    // ------------------------------------------------------------ rules

    fn open_lobby(&mut self, purpose: Purpose) {
        let new = RoomConfig::default().initial_settings();
        let shared = self.ui().ctx.shared.clone();
        let mut s = shared.borrow_mut();
        let (settings, bots) = match purpose {
            Purpose::Live => match &s.hud {
                Some(hud) => (hud.settings.clone(), vec![]),
                None => return,
            },
            Purpose::Offline => {
                let last = || rules::from_line(&s.settings.offline_setup);
                self.rules.clone().or_else(last).unwrap_or((new, vec![]))
            }
            Purpose::Create { public } => (RoomSettings { public, ..new }, vec![]),
            // As it was the last time, today.
            Purpose::Home => self.at_home.clone().unwrap_or((new, vec![])),
        };
        s.form = Some(Form::new(purpose, settings, bots));
        (s.looking.maps, s.looking.cards) = (0, 0);
        drop(s);
        self.ui().open(Page::Lobby);
    }

    /// The form is filled in.
    fn start_as_decided(&mut self) {
        let shared = self.ui().ctx.shared.clone();
        let Some(form) = shared.borrow_mut().form.take() else { return };
        let decided = (form.draft, form.bots);
        self.plans.spectate = false;
        match form.purpose {
            Purpose::Live => {}
            Purpose::Offline => {
                shared.borrow_mut().settings.offline_setup = rules::to_line(&decided.0, &decided.1);
                self.save_in = Some(1.0);
                self.rules = Some(decided);
                self.start(Target::Offline);
            }
            Purpose::Create { .. } => {
                let room = RoomSelector::Create { private: !decided.0.public };
                (self.plans.founding, self.plans.hosting) = (Some(decided), None);
                let via = Via::Address(self.server());
                self.start(Target::Server { via, room });
            }
            Purpose::Home => {
                self.at_home = Some(decided.clone());
                self.host(Some(decided));
            }
        }
    }
    /// We have just come into a room that was opened for us: makes it what it is meant to be.
    fn found(&mut self, slot: usize) {
        let Some((settings, bots)) = self.plans.founding.take() else { return };
        self.send(slot, Some(ClientMsg::SetSettings(Box::new(settings))));
        for b in bots {
            self.send(slot, Some(ClientMsg::AddBot { level: b.level, team: b.team }));
        }
    }

    /// Keeps the open form and the room in step, and the list of rooms fresh.
    fn update_forms(&mut self, dt: f64) {
        let page = self.ui().page();
        let shared = self.ui().ctx.shared.clone();
        if self.asked
            && self.frozen()
            && let Some(still) = self.room.as_ref().and_then(LocalRoom::look)
        {
            if let Some(hud) = &mut shared.borrow_mut().hud {
                hud.look_at(still.settings, still.roster);
            }
            for (id, why) in still.refusals {
                let slot = {
                    let s = shared.borrow();
                    let locals = s.hud.iter().flat_map(|h| &h.locals);
                    locals.filter(|l| l.id == id).map(|l| l.slot).next()
                };
                self.refused(slot, &why);
            }
        }
        self.asked = false;
        let news = {
            let mut s = shared.borrow_mut();
            let s = &mut *s;
            let live = s.form.as_ref().is_some_and(Form::live);
            match (&mut s.form, &s.hud) {
                (Some(form), Some(hud)) if live && page == Some(Page::Lobby) => {
                    form.confirmed(&hud.settings);
                    form.update(dt)
                }
                (Some(form), _) if live => {
                    let last = form.flush();
                    s.form = None;
                    last
                }
                (Some(form), _) => form.update(dt),
                _ => None,
            }
        };
        if let Some(settings) = news {
            self.tell(None, ClientMsg::SetSettings(settings));
        }

        if page != Some(Page::Browser) {
            self.lister = None;
            return;
        }
        let server = self.server();
        if self.lister.as_ref().is_none_or(|l| l.0 != server) {
            self.lister = Some((server.clone(), RoomLister::new(server)));
        }
        let lister = &self.lister.as_ref().expect("just made").1;
        let browser = &mut shared.borrow_mut().browser;
        if let Some(answer) = lister.answer() {
            browser.answered(answer);
        }
        if browser.update(dt) {
            lister.ask();
        }
    }

    fn pick(&mut self, slot: usize, index: usize) {
        let shared = self.ui().ctx.shared.clone();
        let msg = shared.borrow_mut().hud.as_mut().and_then(|h| h.choose(slot, index));
        self.send(slot, msg);
    }

    // ------------------------------------------------------------ keys outside of controls

    fn hotkeys(&mut self) {
        let playing = self.flow.stage() == Stage::Playing;
        let shared = self.ui().ctx.shared.clone();
        let controls = shared.borrow().settings.controls.clone();
        let input = &self.input;
        let pause = |device: Device| {
            // There has to be a way.
            let kind = input::kind(device);
            let unset = controls.sources(kind, Deed::Pause).next().is_none();
            let usual = match kind {
                Kind::Keyboard => Source::Key(crate::controls::ESCAPE),
                Kind::Pad => Source::Button(pad::START),
            };
            input.just(device, Deed::Pause, &controls)
                || (unset && input.just_source(device, usual))
        };
        let seats: Vec<_> = self.couch.seats().map(|(i, s)| (i, s.device)).collect();
        let chatting = |slot: &usize| {
            let s = shared.borrow();
            s.hud.as_ref().is_some_and(|h| h.social.menus.contains_key(slot))
        };
        let paused: Vec<_> = seats.iter().filter(|s| pause(s.1)).map(|s| s.0).collect();
        if let Some(page) = self.ui().page() {
            if shared.borrow().capture.is_some() {
                if self.cancel {
                    shared.borrow_mut().capture = None;
                }
                return;
            }
            let owner = shared.borrow().owner;
            // Escape and the B button; Start also closes the pause menu.
            let start = playing && paused.iter().any(|&p| owner.is_none_or(|o| o == p));
            if self.cancel || start {
                if matches!(page, Page::Connecting | Page::Lost) {
                    self.perform(Action::Leave);
                    self.audio().play_ui("ui_back");
                } else if self.ui().back() {
                    self.audio().play_ui("ui_back");
                }
            }
            if page != Page::CouchPause || self.ui().page() != Some(page) {
                return;
            }
        } else if playing && let Some(&slot) = paused.first() {
            if chatting(&slot) {
                if let Some(hud) = &mut shared.borrow_mut().hud {
                    hud.social.back(slot);
                }
                return;
            }
            return self.open_pause(Some(slot));
        }
        if !playing {
            return;
        }
        for (slot, device) in seats {
            if let Some(tutorial) = &mut self.career.tutorial {
                if self.input.just(device, Deed::Scores, &controls) {
                    tutorial.skip();
                }
            } else if self.input.just(device, Deed::Scores, &controls)
                && let Device::Pad(n) = device
                && !self.boards.remove(&n)
            {
                self.boards.insert(n);
            }
            let busy = shared.borrow().owner == Some(slot) && self.ui().page().is_some();
            if !busy && !self.talk(slot, device) {
                self.choose_or_emote(slot, device);
            }
        }
    }

    /// Chat, votes, and going from watching to playing. Returns whether that was what a key was
    /// for, which may mean other things as well.
    fn talk(&mut self, slot: usize, device: Device) -> bool {
        let shared = self.ui().ctx.shared.clone();
        let mut guard = shared.borrow_mut();
        let s = &mut *guard;
        let (controls, couch) = (&s.settings.controls, self.couch.count() > 1);
        let mouse = self.base().get_global_mouse_position();
        let input = &self.input;
        let just = |deed| input.just(device, deed, controls);
        let click = device == Device::Keyboard && input.just_source(device, Source::Mouse(1));
        let Some(hud) = &mut s.hud else { return false };
        let mut msg = None;
        for (deed, yes) in [(Deed::VoteYes, true), (Deed::VoteNo, false)] {
            if just(deed) && !hud.spectates(slot) {
                msg = msg.or(hud.social.cast(slot, yes));
            }
        }
        let picking = hud.is_picking(slot);
        if just(Deed::Chat) && !picking {
            hud.social.toggle_menu(slot);
        } else if picking {
            hud.social.menus.remove(&slot);
        }
        let open = hud.social.menus.contains_key(&slot);
        let on_menu = device == Device::Keyboard && open && ui::talk::on_menu(couch, slot, mouse);
        if device == Device::Keyboard {
            s.on_menu = on_menu.then_some(slot);
        }
        let mut used = false;
        if open {
            let pressed = Deed::EMOTES.iter().position(|&d| just(d));
            let clicked = click.then(|| ui::talk::row_at(couch, slot, mouse)).flatten();
            if let Some(i) = pressed.or(clicked) {
                used = true;
                msg = hud.social.press(slot, i).map(ClientMsg::Chat).or(msg);
            }
        }
        let on_button = !couch && ui::hud::join_rect().contains_point(mouse);
        if hud.spectates(slot) && !picking && (just(Deed::Jump) || (click && on_button)) {
            let watch = hud.local(slot).and_then(|l| l.changing) == Some(false);
            hud.wish(slot, watch);
            msg = Some(ClientMsg::SetSpectating(watch));
        }
        drop(guard);
        self.send(slot, msg);
        used
    }

    /// The keys for that are partly the same.
    fn choose_or_emote(&mut self, slot: usize, device: Device) {
        let shared = self.ui().ctx.shared.clone();
        let mut s = shared.borrow_mut();
        let (controls, mut pick, mut msg) = (s.settings.controls.clone(), None, None);
        let input = &self.input;
        let first = |deeds: &[Deed]| deeds.iter().position(|&d| input.just(device, d, &controls));
        let Some(hud) = &mut s.hud else { return };
        let Some(offer) = hud.local(slot).and_then(|l| l.offer.as_ref()) else {
            drop(s);
            if let Some(i) = first(&Deed::EMOTES) {
                self.send(slot, Some(ClientMsg::Emote(i as u8)));
            }
            return;
        };
        let ready = offer.age > PICK_GRACE;
        let full = hud.is_picking(slot);
        if !full || device == Device::Keyboard {
            pick = first(&Deed::PICKS);
        }
        if full && hud.couch() && ready {
            let just = |source| input.just_source(device, source);
            use Source::{Axis, Button, Key};
            let (back, on, ok): (&[Source], &[Source], &[Source]) = match device {
                Device::Keyboard => (
                    &[Key(65), Key(crate::controls::KEY_LEFT), Key(crate::controls::KEY_UP)],
                    &[Key(68), Key(crate::controls::KEY_RIGHT), Key(crate::controls::KEY_DOWN)],
                    &[Key(32), Key(crate::controls::ENTER)],
                ),
                // Along the cards, whether they are next to or above each other.
                Device::Pad(_) => (
                    &[Button(pad::LEFT), Button(pad::UP), Axis(0, false), Axis(1, false)],
                    &[Button(pad::RIGHT), Button(pad::DOWN), Axis(0, true), Axis(1, true)],
                    &[Button(pad::A)],
                ),
            };
            if back.iter().any(|&b| just(b)) {
                hud.steer(slot, -1);
            } else if on.iter().any(|&b| just(b)) {
                hud.steer(slot, 1);
            }
            if ok.iter().any(|&b| just(b)) {
                msg = hud.accept(slot);
            }
            if device == Device::Keyboard && input.touched == Touched::Mouse {
                let under = ui::couch::card_at(hud, slot, self.base().get_global_mouse_position());
                hud.point_at(slot, under);
                if under.is_some() && just(Source::Mouse(1)) {
                    pick = under;
                }
            }
        }
        drop(s);
        self.send(slot, msg);
        if let Some(i) = pick.filter(|_| ready) {
            self.pick(slot, i);
        }
    }

    // ------------------------------------------------------------ interface

    fn update_ui(&mut self, dt: f64) {
        if self.flow.stage() == Stage::Lost && self.ui().page() == Some(Page::Menu) {
            self.flow.leave(); // by way of the "join" page
        }
        self.update_forms(dt);
        self.update_workshop(dt);
        let playing = self.flow.stage() == Stage::Playing;
        // Let something happen first, so that there is something behind the page.
        if playing && self.session.as_ref().is_some_and(|s| s.age > 1.0) {
            self.open_requested_page();
        }
        if let Some(c) = &mut self.ui().ctx.shared.borrow_mut().capture {
            c.age += dt;
        }
        let shared = self.ui().ctx.shared.clone();
        let stale = |c: &Capture| c.conflict.is_none() && c.age > CAPTURE_SECONDS;
        if self.ui().page() != Some(Page::Controls)
            || shared.borrow().capture.as_ref().is_some_and(stale)
        {
            shared.borrow_mut().capture = None;
        }

        // Everybody aims at something. The mouse pointer shows it for the one who has the mouse.
        let solo = self.couch.solo();
        let mut cursor = Cursor::Hidden;
        let mut reticles = vec![];
        // Whoever has nothing to choose can still move about, but hardly sees anything.
        let covered = shared.borrow().hud.as_ref().is_some_and(|h| h.picking_fullscreen());
        for (slot, seat) in self.couch.seats() {
            let mine = playing && !self.ui.as_ref().is_some_and(|ui| ui.captures_input(slot));
            let look = {
                let s = shared.borrow();
                let hud = s.hud.as_ref();
                let id = hud.and_then(|h| h.local(slot)).map(|l| l.id);
                let alive = hud.zip(id).is_some_and(|(h, id)| h.alive(id));
                let entry = hud.zip(id).and_then(|(h, id)| h.roster.get(&id));
                entry.filter(|_| alive || solo).map(|e| e.look)
            };
            let color = look.filter(|_| !solo).map(ui::player_color);
            let watches = {
                let s = shared.borrow();
                s.hud.as_ref().is_some_and(|h| h.spectates(slot))
            };
            match seat.device {
                Device::Keyboard if watches => cursor = Cursor::Normal,
                Device::Pad(_) if watches => {}
                Device::Keyboard if mine => {
                    let dot = color.unwrap_or(Color::from_rgb(1.0, 0.42, 0.29));
                    cursor = Cursor::Crosshair(dot);
                }
                Device::Keyboard => cursor = Cursor::Normal,
                Device::Pad(_) if mine && look.is_some() && !covered => {
                    let session = self.session.as_ref();
                    let at = match self.args.autoplay {
                        true => session.map(|s| s.last_aim(slot)),
                        false => self.input.aim(seat.device),
                    };
                    reticles.extend(at.map(|at| (self.world_to_screen(at), color)));
                }
                Device::Pad(_) => {}
            }
        }
        // Nobody uses the mouse, except perhaps for the menu.
        if cursor == Cursor::Hidden
            && (!playing || self.ui().page().is_some())
            && self.input.touched == Touched::Mouse
        {
            cursor = Cursor::Normal;
        }
        self.input.show_cursor(cursor);

        let offline = self.flow.offline();
        let ping = self.session.as_ref().and_then(|s| s.links().next()?.ping).filter(|_| !offline);
        let controls = shared.borrow().settings.controls.clone();
        // With several people, holding the button on a pad means leaving: there it is a switch.
        self.boards.retain(|&n| {
            let slot = self.couch.slot_of(Device::Pad(n));
            slot.and_then(|s| self.couch.seat(s)).is_some_and(|s| !solo && s.leaving() == 0.0)
        });
        let holding = |(_, s): (usize, &couch::Seat)| {
            (solo || s.device == Device::Keyboard)
                && self.input.held(s.device, Deed::Scores, &controls)
        };
        let show_board = playing
            && self.career.tutorial.is_none()
            && (self.couch.seats().any(holding)
                || !self.boards.is_empty()
                || self.args.screen == Some(Page::Scoreboard));
        let seats: Vec<_> = self
            .couch
            .seats()
            .map(|(slot, s)| SeatView {
                slot,
                device: s.device,
                status: s.status.clone(),
                lost: s.lost,
                leaving: if solo { 0.0 } else { s.leaving() },
            })
            .collect();
        let taken = |n: &i32| self.couch.slot_of(Device::Pad(*n)).is_some();
        let free_pads = !self.input.pads().iter().all(taken);
        let (stage, reconnecting, reason) =
            (self.flow.stage(), self.flow.reconnecting, self.flow.reason.clone());
        let (dropped, remedy) = (self.flow.dropped, self.flow.remedy.clone());
        let server = self.server();
        let trouble = self.trouble.as_deref().into_iter().chain(self.career.trouble());
        let trouble: Vec<String> = trouble.map(String::from).collect();
        {
            let mut s = self.ui().ctx.shared.borrow_mut();
            s.trouble = trouble;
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
            s.reticles = reticles;
            s.seats = seats;
            s.free_pads = free_pads;
        }
        let sound = self.career.update(&mut shared.borrow_mut(), dt);
        if let Some(id) = sound {
            self.audio().play_ui(id);
        }
        if self.inviting && self.ui().page() != Some(Page::Welcome) {
            self.inviting = false;
            shared.borrow_mut().settings.welcomed = true;
            self.save_in = Some(0.0);
        }
        self.ui().update(dt);
    }

    // ------------------------------------------------------------ the workshop

    fn update_workshop(&mut self, dt: f64) {
        let wanted = self.ui().page() == Some(Page::Workshop);
        if wanted && self.workshop.is_none() {
            let me: Gd<Node> = self.to_gd().upcast();
            let mut workshop = Workshop::new(&me, &self.ui().ctx);
            if let Some(map) = self.args.editor_map.take() {
                workshop.open_map(&map);
            }
            self.workshop = Some(workshop);
        }
        let Some(workshop) = &mut self.workshop else { return };
        if workshop.is_open() != wanted {
            if wanted {
                workshop.show()
            } else {
                workshop.hide()
            }
            // Whatever is being held was not meant for what comes now.
            self.input.let_go();
        }
        if !wanted {
            return;
        }
        self.input.touched = Touched::Mouse;
        let (orders, sounds) = workshop.update(dt);
        for id in sounds {
            self.audio().play_ui(id);
        }
        for order in orders {
            match order {
                Order::Leave => {
                    self.ui().back();
                }
                Order::Play { map, bots, level, test } => {
                    self.plans.from_workshop = true;
                    self.start(Target::Map { map, bots, level, test });
                }
                Order::Host(map) => {
                    self.plans.from_workshop = true;
                    (self.plans.hosting, self.plans.founding) = (Some(map), None);
                    let room = RoomSelector::Create { private: true };
                    self.perform(Action::PlayOnline(room));
                }
                // It does these itself.
                Order::OpenFile | Order::SaveFile { .. } => {}
            }
        }
    }

    /// We are in a room that was opened from the workshop.
    fn prepare_room(&mut self, slot: usize, welcome: &Welcome) {
        if self.flow.testing()
            && let Some(hud) = &mut self.ui().ctx.shared.borrow_mut().hud
        {
            hud.toast(ToastKind::Info, None, "Test play: Escape goes back to the editor");
        }
        // Once: the host may change their mind about it.
        if let Some(map) = self.plans.hosting.take()
            && welcome.host == Some(welcome.you)
            && !welcome.settings.custom_maps.contains(&map)
        {
            let mut settings = welcome.settings.clone();
            settings.custom_maps = vec![*map];
            settings.maps.clear();
            self.send(slot, Some(ClientMsg::SetSettings(settings)));
        }
    }

    /// `--screen`
    fn open_requested_page(&mut self) {
        if let Some(goal) =
            self.args.unlock.take().and_then(|n| crate::progress::goals::GOALS.get(n))
        {
            self.ui().ctx.shared.borrow_mut().extra.unlocks.push_back((0, goal, 0.0));
        }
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
                if page == Page::CouchPause {
                    let last = self.couch.seats().last().map(|s| s.0);
                    return self.open_pause(last);
                }
                if page == Page::Lobby {
                    if let Some(tab) = self.args.lobby_tab {
                        self.ui().ctx.shared.borrow_mut().looking.tab = tab;
                    }
                    let live = self.flow.stage() == Stage::Playing;
                    return self.open_lobby(if live { Purpose::Live } else { Purpose::Offline });
                }
                self.ui().open(page);
            }
        }
    }

    fn save_settings(&mut self) {
        self.save_in = None;
        let text = self.ui().ctx.shared.borrow().settings.to_text();
        // Closed: that has been said. None: this run is scripted.
        let Some(file) = self.settings_file.as_ref().filter(|f| !f.closed()) else { return };
        if let Err(e) = file.write(&text) {
            godot_warn!("cannot save settings: {e}");
        }
    }

    fn load_settings(&mut self) -> Settings {
        let mut file = Kept::at(user_path(SETTINGS_FILE));
        let random = RandomState::new().hash_one(0);
        let (settings, new, trouble) = settings::read(&mut file, random);
        // Names that were made up are there to stay.
        self.save_in = new.then_some(0.0);
        (self.settings_file, self.trouble) = (Some(file), trouble);
        settings
    }

    // ------------------------------------------------------------ automation

    /// `--press`, `--shot` and `--quit-after`.
    fn harness(&mut self) {
        while self.args.press.first().is_some_and(|p| self.elapsed >= p.at) {
            let press = self.args.press.remove(0);
            if let Pressed::Shot(path) = &press.what {
                self.save_screenshot(path);
                continue;
            }
            // `stick@` alone is enough to play with a gamepad.
            if let (Pressed::Stick(..), Some(n)) = (&press.what, press.pad) {
                self.couch.follow(Device::Pad(n));
            }
            let controls = self.ui().ctx.shared.borrow().settings.controls.clone();
            self.input.simulate(&press, &controls);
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

fn user_path(file: &str) -> String {
    ProjectSettings::singleton().globalize_path(file).to_string()
}

/// Where the maps of the player are.
fn maps_dir(args: &Args) -> std::path::PathBuf {
    match &args.maps_dir {
        Some(dir) => dir.into(),
        None if args.automated() => {
            std::env::temp_dir().join(format!("tumblefire-maps-{}", std::process::id()))
        }
        None => {
            let dir = ProjectSettings::singleton().globalize_path("user://maps");
            dir.to_string().into()
        }
    }
}

/// Where copies of the stats go: somewhere people find them.
fn copy_path() -> String {
    use godot::classes::os::SystemDir;
    let folder = Os::singleton().get_system_dir(SystemDir::DOCUMENTS).to_string();
    if folder.is_empty() || !std::path::Path::new(&folder).is_dir() {
        return user_path("user://tumblefire-stats.cfg");
    }
    format!("{folder}/tumblefire-stats.cfg")
}
