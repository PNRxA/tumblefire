//! Everything in screen space. [`Ui`] owns the nodes; `game_root` feeds it state once per frame
//! and carries out the [`Action`]s the player asked for.
//!
//! * [`kit`] - drawing helper and custom-drawn controls; [`theme`] - fonts and Godot theme.
//! * [`state`] - what the HUD shows, as a function of protocol events (no Godot in there).
//! * [`pages`] - menu, settings and the like; [`hud`] - in-game overlays; [`pick`] - card picks.
//! * [`blob`], [`cards`], [`icons`] - pictures.

mod blob;
mod cards;
mod hud;
mod icons;
mod kit;
mod pages;
mod pick;
pub mod state;
mod theme;

use crate::app::{Remedy, Stage};
use crate::settings::Settings;
use godot::classes::{CanvasLayer, Control, Node};
use godot::prelude::*;
use kit::Fonts;
pub use kit::set_nav;
use state::HudState;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use tumblefire_core::protocol::RoomSelector;

/// Things to look at that take over the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    Menu,
    Customize,
    Join,
    Settings,
    Connecting,
    Lost,
    Pause,
    /// Only for `--screen`: the scoreboard as if Tab were held.
    Scoreboard,
}

impl Page {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "menu" => Self::Menu,
            "customize" | "customise" => Self::Customize,
            "join" => Self::Join,
            "settings" => Self::Settings,
            "connecting" => Self::Connecting,
            "disconnected" => Self::Lost,
            "pause" => Self::Pause,
            "scoreboard" => Self::Scoreboard,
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
    PlayOffline,
    Open(Page),
    /// Close the current page.
    Back,
    /// Give up on the current game or connection attempt.
    Leave,
    Retry,
    Quit,
    /// `Shared::settings` changed.
    SettingsChanged,
    /// Name or look changed (in `Shared::settings`).
    ProfileChanged,
    /// Choose a card of the current offer.
    Pick(usize),
    SetBotFill(u8),
    CopyCode,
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
    /// Round trip in ms; `None` offline.
    pub ping: Option<u32>,
    pub offline: bool,
    /// Tab is held.
    pub scoreboard: bool,
    /// Where to draw a crosshair, when the mouse cursor cannot show it.
    pub crosshair: Option<Vector2>,
    /// A page is open on top of the game.
    pub covered: bool,
    /// The player aims with a gamepad.
    pub pad: bool,
}

#[derive(Clone)]
pub struct Ctx {
    pub fonts: Fonts,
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
}

impl Ui {
    /// Builds all nodes below `parent`, on a canvas layer of their own.
    pub fn new(mut parent: Gd<Node>, settings: Settings) -> Self {
        let fonts = theme::fonts();
        let theme = theme::build(&fonts);
        let shared = Shared {
            settings,
            hud: None,
            stage: Stage::Menu,
            target: String::new(),
            reconnecting: false,
            reason: String::new(),
            dropped: false,
            remedy: Remedy::Retry,
            server: String::new(),
            ping: None,
            offline: true,
            scoreboard: false,
            crosshair: None,
            covered: false,
            pad: false,
        };
        let ctx = Ctx {
            fonts,
            shared: Rc::new(RefCell::new(shared)),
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
        let backdrop = pages::backdrop(&ctx, &root);
        let dim = pages::dim(&ctx, &root);
        let pages = pages::build(&ctx, &root);
        hud::build_crosshair(&ctx, &root);
        Self { ctx, pages, pick, hud, backdrop, dim, stack: vec![Page::Menu], shown: None }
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

    /// Whether the player's input goes to the interface instead of the blob.
    pub fn captures_input(&self) -> bool {
        let s = self.ctx.shared.borrow();
        !self.stack.is_empty() || s.hud.as_ref().is_some_and(|h| h.picking_fullscreen())
    }

    /// Whether a card can be chosen now (not in the first moments, while buttons get mashed).
    pub fn pick_ready(&self) -> bool {
        self.pick.ready()
    }

    // ---------------------------------------------------------------- per frame

    pub fn take_actions(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.ctx.actions.borrow_mut())
    }

    /// Call after updating `ctx.shared`.
    pub fn update(&mut self, dt: f64) {
        kit::tick(dt);
        let playing = {
            let mut s = self.ctx.shared.borrow_mut();
            s.covered = !self.stack.is_empty();
            s.stage == Stage::Playing
        };
        let page = self.page();
        if self.shown != page {
            self.shown = page;
            for (&p, node) in &mut self.pages {
                node.root.set_visible(Some(p) == page);
            }
            if let Some(node) = page.and_then(|p| self.pages.get_mut(&p)) {
                node.opened();
            }
        }
        self.backdrop.set_visible(!playing);
        self.dim.set_visible(playing && page.is_some());
        self.hud.set_visible(playing);
        self.pick.update(&self.ctx, playing && page.is_none());
        for control in self.ctx.animated.borrow_mut().iter_mut() {
            if control.is_visible_in_tree() {
                control.queue_redraw();
            }
        }
    }
}
