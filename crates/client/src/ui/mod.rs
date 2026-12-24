//! Everything in screen space. [`Ui`] owns the nodes; `game_root` feeds it state once per frame
//! and carries out the [`Action`]s the player asked for.
//!
//! * [`kit`] - drawing helper and custom-drawn controls; [`theme`] - Godot's own controls;
//!   [`wall`] - what is behind the menus, and the logo.
//! * [`state`] - what the HUD shows, as a function of protocol events (no Godot in there).
//! * [`couch`] - what is different with several people on this machine; [`controls`] - the page
//!   for changing keys.
//! * [`pages`] - menu, settings and the like; [`hud`] - in-game overlays; [`pick`] - card picks.
//! * [`wardrobe`], [`codex`], [`profile`], [`howto`], [`range`], [`data`] - pages with a file of
//!   their own, made of [`grid`] and [`tabs`]; [`studio`] - the arena on a page; [`extra`] - what
//!   they need to know.
//! * [`online`] - playing with friends by code.
//! * [`lobby`] - rules and players of a game ([`rules`], [`custom`]); [`browser`] - public rooms.
//! * [`modes`], [`teams`] - what modes and teams add to the HUD; [`talk`] - chat and votes
//!   ([`social`]).
//! * [`blob`], [`cards`], [`icons`] - pictures.

pub mod blob;
pub mod brand;
pub mod browser;
mod cards;
mod codex;
pub mod controls;
pub mod couch;
mod custom;
mod data;
pub mod extra;
mod grid;
mod howto;
pub mod hud;
pub mod icons;
pub mod kit;
pub mod lobby;
mod modes;
pub mod online;
pub mod pages;
mod pick;
pub mod profile;
pub mod proofs;
mod range;
pub mod rules;
pub mod social;
pub mod state;
mod studio;
mod tabs;
pub mod talk;
pub mod teams;
mod theme;
pub mod wall;
mod wardrobe;

use crate::app::{Kept, Remedy, Stage, Via};
use crate::controls::{Deed, Kind};
use crate::couch::{Device, Status};
use crate::net::range::Order;
use crate::settings::Settings;
pub use blob::player_color;
use browser::Browser;
use controls::Capture;
use extra::Extra;
use godot::classes::{CanvasLayer, Control, Node};
use godot::prelude::*;
use kit::Fonts;
pub use kit::set_nav;
use rules::{Form, Purpose};
use state::HudState;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use tumblefire_core::protocol::{ClientMsg, PlayerId, RoomSelector};
pub use wardrobe::shuffle;

/// Things to look at that take over the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    Menu,
    Customize,
    Join,
    /// The same for the code of a friend who is the host.
    Friend,
    /// The rules of a game: before it, or in the middle.
    Lobby,
    /// Public rooms.
    Browser,
    Settings,
    Controls,
    Connecting,
    Lost,
    Pause,
    /// A small one for one of several local players, while the others go on.
    CouchPause,
    Codex,
    Profile,
    HowTo,
    /// Offers a lesson to somebody new.
    Welcome,
    /// After the lesson.
    Graduated,
    /// Instead of the pause page on the practice range.
    Range,
    /// Stats and unlocks.
    Data,
    /// For the host of a game that friends join by code.
    Online,
    /// Asks the host whether they mean it.
    Ending,
    /// The map editor, which has a node of its own.
    Workshop,
    /// Only for `--screen`: the scoreboard as if Tab were held.
    Scoreboard,
}

impl Page {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "menu" => Self::Menu,
            "customize" | "customise" => Self::Customize,
            "join" => Self::Join,
            "setup" | "lobby" => Self::Lobby,
            "browser" | "rooms" => Self::Browser,
            "settings" => Self::Settings,
            "controls" => Self::Controls,
            "connecting" => Self::Connecting,
            "disconnected" => Self::Lost,
            "pause" => Self::Pause,
            "editor" => Self::Workshop,
            "scoreboard" => Self::Scoreboard,
            "codex" => Self::Codex,
            "profile" => Self::Profile,
            "howto" => Self::HowTo,
            "welcome" => Self::Welcome,
            "graduated" => Self::Graduated,
            "range" => Self::Range,
            "data" => Self::Data,
            "friend" => Self::Friend,
            "online" => Self::Online,
            "ending" => Self::Ending,
            _ => return None,
        })
    }
}

/// What the player wants.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Play a sound of the interface.
    Sound(&'static str),
    PlayOnline(RoomSelector),
    /// The same, but only to look on.
    Watch(RoomSelector),
    /// Go to a friend's game, to play or only to look on. The code is complete.
    JoinFriend {
        code: String,
        watch: bool,
    },
    /// Somebody has begun to type such a code elsewhere.
    TypeFriend(String),
    /// Try again to let friends find the game that runs here.
    Announce,
    /// Let newcomers into it, or stop doing so.
    Door(bool),
    /// Another code for it, as somebody has the present one who should not.
    NewCode,
    /// Stop hiding everybody's address in it, as the lilypad server is too old for that.
    StopHiding,
    /// Decide on the rules.
    Setup(Purpose),
    /// Play by the rules in `Shared::form`.
    Start,
    /// Tell the room something: from this seat, or as the host (else, from whoever opened the
    /// page).
    Send(Option<usize>, ClientMsg),
    /// Stop hearing from somebody, or start again.
    Mute(PlayerId),
    Open(Page),
    /// Close the current page.
    Back,
    /// Close all of them, and go on playing.
    Resume,
    /// Give up on the current game or connection attempt.
    Leave,
    /// The same, although it ends the game for others.
    LeaveAnyway,
    Retry,
    Quit,
    /// `Shared::settings` changed.
    SettingsChanged,
    /// Name or look changed (in `Shared::settings`).
    ProfileChanged,
    /// Choose a card of the current offer (only one person plays here).
    Pick(usize),
    /// Somebody clicked on this place on the couch.
    Seat(usize),
    /// Takes somebody out.
    DropOut(usize),
    /// Wait for a key for this binding.
    Rebind(Kind, Deed, usize),
    /// Whether to take a key away from what it was for.
    AnswerRebind(bool),
    ResetControls(Kind),
    CopyCode,
    Tutorial,
    Practice,
    /// Change something about the practice range.
    Range(Order),
    /// Forget the selected person's stats.
    ResetStats,
    /// Save everybody's, to or from a place where they are easy to find.
    ExportStats,
    ImportStats,
}

/// State that the drawing closures and button handlers can reach.
pub struct Shared {
    pub settings: Settings,
    /// `Some` while in a room.
    pub hud: Option<HudState>,
    pub stage: Stage,
    /// Address or description of what we are connecting to.
    pub target: String,
    pub reconnecting: bool,
    /// Why there is no connection, whether there was one, and what to do about it.
    pub reason: String,
    pub dropped: bool,
    pub remedy: Remedy,
    /// Where joining a room would take us.
    pub server: String,
    /// How we got to where we are, or would have.
    pub via: Option<Via>,
    /// Playing with friends by code: whether that can be done, and how it is going.
    pub online: crate::net::online::View,
    /// See [`crate::app::Flow::kept`].
    pub kept: Option<Kept>,
    /// What there is so far of the code of a friend.
    pub typed: String,
    /// Round trip in ms; `None` offline.
    pub ping: Option<u32>,
    pub offline: bool,
    /// Tab is held.
    pub scoreboard: bool,
    /// Where to draw crosshairs that the mouse cursor cannot show, and in which colour.
    pub reticles: Vec<(Vector2, Option<Color>)>,
    /// A page is open on top of the game.
    pub covered: bool,
    /// Who plays on this machine.
    pub seats: Vec<SeatView>,
    /// Whose name and look the menu is about.
    pub selected: usize,
    /// Who opened the page, with several local players.
    pub owner: Option<usize>,
    /// There is a gamepad that nobody uses.
    pub free_pads: bool,
    pub capture: Option<Capture>,
    pub extra: Extra,
    /// The rules being decided on.
    pub form: Option<Form>,
    pub looking: lobby::Looking,
    pub library: Vec<custom::Custom>,
    pub browser: Browser,
    /// Whose chat menu the mouse is on.
    pub on_menu: Option<usize>,
    /// What is wrong with the files of the player, for the menu.
    pub trouble: Vec<String>,
}

/// A copy of what is worth knowing about a [`crate::couch::Seat`].
#[derive(Clone, Debug, PartialEq)]
pub struct SeatView {
    pub slot: usize,
    pub device: Device,
    pub status: Status,
    pub lost: Option<f64>,
    pub leaving: f64,
}

impl Shared {
    /// Before anything has happened.
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            hud: None,
            stage: Stage::Menu,
            target: String::new(),
            reconnecting: false,
            reason: String::new(),
            dropped: false,
            remedy: Remedy::Retry,
            server: String::new(),
            via: None,
            online: Default::default(),
            kept: None,
            typed: String::new(),
            ping: None,
            offline: true,
            scoreboard: false,
            reticles: vec![],
            covered: false,
            seats: vec![],
            selected: 0,
            owner: None,
            free_pads: false,
            capture: None,
            extra: Extra::default(),
            form: None,
            looking: Default::default(),
            library: vec![],
            browser: Default::default(),
            on_menu: None,
            trouble: vec![],
        }
    }
    /// Which set of controls somebody uses.
    pub fn kind_of(&self, slot: usize) -> Kind {
        let seat = self.seats.iter().find(|s| s.slot == slot);
        seat.map_or(Kind::Keyboard, |s| crate::input::kind(s.device))
    }
    pub fn couch(&self) -> bool {
        self.seats.len() > 1
    }
}

#[derive(Clone)]
pub struct Ctx {
    pub fonts: Fonts,
    /// For Godot's own controls.
    pub theme: Gd<godot::classes::Theme>,
    pub shared: Rc<RefCell<Shared>>,
    actions: Rc<RefCell<Vec<Action>>>,
    /// Controls with custom drawing.
    animated: Rc<RefCell<Vec<Gd<Control>>>>,
}

impl Ctx {
    pub fn act(&self, action: Action) {
        self.actions.borrow_mut().push(action);
    }
}

pub struct Ui {
    pub ctx: Ctx,
    pages: BTreeMap<Page, pages::PageNode>,
    pick: pick::PickView,
    hud: Gd<Control>,
    /// Behind the pages when there is no game.
    backdrop: Gd<Control>,
    /// Between game and page.
    dim: Gd<Control>,
    /// Open pages, topmost last. Empty while playing.
    stack: Vec<Page>,
    shown: Option<Page>,
    /// The profile that the open page is up to date with.
    selected: usize,
    /// See `make_way`.
    hides: bool,
    menu_x: f32,
}

impl Ui {
    /// Builds all nodes below `parent`, on a canvas layer of their own.
    pub fn new(mut parent: Gd<Node>, settings: Settings) -> Self {
        let fonts = Fonts::load();
        let theme = theme::build(&fonts);
        let ctx = Ctx {
            fonts,
            theme: theme.clone(),
            shared: Rc::new(RefCell::new(Shared::new(settings))),
            actions: Rc::default(),
            animated: Rc::default(),
        };

        let mut canvas = CanvasLayer::new_alloc();
        canvas.set_layer(10);
        canvas.set_name("Ui");
        parent.add_child(&canvas);
        let mut root = Control::new_alloc();
        root.set_theme(&theme);
        root.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
        root.set_size(kit::v2(kit::W, kit::H));
        canvas.add_child(&root);

        // In drawing order.
        let hud = hud::build(&ctx, &root);
        let pick = pick::PickView::new(&ctx, &root);
        hud::build_scoreboard(&ctx, &root);
        let backdrop = wall::build(&ctx, &root);
        let dim = pages::dim(&ctx, &root);
        let pages = pages::build(&ctx, &root);
        hud::build_party(&ctx, &root);
        hud::build_crosshair(&ctx, &root);
        Self {
            ctx,
            pages,
            pick,
            hud,
            backdrop,
            dim,
            stack: vec![Page::Menu],
            shown: None,
            selected: 0,
            hides: false,
            menu_x: 0.0,
        }
    }

    /// Shows a sheet of [`proofs`] on top of everything, or saves the pictures of [`brand`].
    pub fn prove(&self, sheet: &str, save_to: Option<String>) {
        if let Some(root) = self.hud.get_parent_control() {
            match save_to {
                None if sheet != "brand" => proofs::build(&self.ctx, &root, sheet),
                folder => brand::build(&self.ctx, &root, folder),
            }
        }
    }

    // ---------------------------------------------------------------- pages

    pub fn page(&self) -> Option<Page> {
        self.stack.last().copied()
    }
    /// Shows only this page (or none).
    pub fn reset(&mut self, page: Option<Page>) {
        self.stack = page.into_iter().collect();
    }
    pub fn open(&mut self, page: Page) {
        if self.page() != Some(page) {
            self.stack.push(page);
        }
    }
    /// Closes the topmost page, unless there is nothing behind it.
    pub fn back(&mut self) -> bool {
        let playing = self.ctx.shared.borrow().stage == Stage::Playing;
        let can = self.stack.len() > 1 || (playing && !self.stack.is_empty());
        if can {
            self.stack.pop();
        }
        can
    }

    /// Closes all pages, if there is a game behind them.
    pub fn resume(&mut self) {
        if self.ctx.shared.borrow().stage == Stage::Playing {
            self.stack.clear();
        } else {
            self.back();
        }
    }

    /// Whether a page covers the game for everybody.
    pub fn covers(&self) -> bool {
        self.page().is_some_and(|p| p != Page::CouchPause)
    }

    /// Whether somebody's input goes to the interface instead of their blob.
    pub fn captures_input(&self, slot: usize) -> bool {
        let s = self.ctx.shared.borrow();
        self.covers()
            || (!self.stack.is_empty() && s.owner.is_none_or(|o| o == slot))
            || s.on_menu == Some(slot)
            || s.hud.as_ref().is_some_and(|h| h.is_picking(slot))
    }

    /// Brings the open page up to date after settings were changed behind its back.
    pub fn refresh(&mut self) {
        if let Some(node) = self.shown.and_then(|p| self.pages.get_mut(&p)) {
            (node.refresh)();
        }
    }

    /// Whether a card can be chosen now (not in the first moments, while buttons get mashed).
    pub fn pick_ready(&self) -> bool {
        self.pick.ready()
    }

    // ---------------------------------------------------------------- per frame

    pub fn take_actions(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.ctx.actions.borrow_mut())
    }

    /// On a couch, the menu of one player closes when cards are dealt that it would hide from
    /// the others, whose time is running. They may open it again.
    fn make_way(&mut self) {
        let (hides, x) = {
            let s = self.ctx.shared.borrow();
            let (hud, owner, covers) = (s.hud.as_ref(), s.owner, self.covers());
            // Nothing happens offline while a page covers everything.
            let running = s.stage == Stage::Playing && !(s.offline && covers);
            let hides = |h: &HudState, o| {
                h.others_pick(o) && (covers || !h.is_picking(o) && h.local_pickers().len() > 1)
            };
            let hides =
                running && s.capture.is_none() && hud.zip(owner).is_some_and(|(h, o)| hides(h, o));
            (hides, couch::menu_x(hud, owner.unwrap_or(0)))
        };
        if hides && !self.hides {
            self.stack.clear();
        }
        self.hides = hides;
        if x != self.menu_x {
            self.menu_x = x;
            self.refresh();
        }
    }

    /// Call after updating `ctx.shared`.
    pub fn update(&mut self, dt: f64) {
        kit::tick(dt);
        self.make_way();
        let playing = {
            let mut s = self.ctx.shared.borrow_mut();
            s.covered = self.covers();
            s.stage == Stage::Playing
        };
        let selected = self.ctx.shared.borrow().selected;
        let page = self.page();
        if self.shown != page {
            self.shown = page;
            self.ctx.shared.borrow_mut().extra.turn = 0;
            for (&p, node) in &mut self.pages {
                node.root.set_visible(Some(p) == page);
            }
            if let Some(node) = page.and_then(|p| self.pages.get_mut(&p)) {
                node.opened();
            }
        } else if self.selected != selected {
            self.refresh();
        }
        self.selected = selected;
        self.backdrop.set_visible(!playing && page != Some(Page::Workshop));
        let covers = self.covers();
        self.dim.set_visible(playing && covers);
        self.hud.set_visible(playing);
        self.pick.update(&self.ctx, playing && !covers);
        for control in self.ctx.animated.borrow_mut().iter_mut() {
            if control.is_visible_in_tree() {
                control.queue_redraw();
            }
        }
    }
}
