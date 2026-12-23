//! What is open on the screen of the workshop, and what the player does there. Drawing is in
//! [`super::overlay`], [`super::panels`] and [`super::shelf`].

use super::check::{Report, check};
use super::fields::{Id, Value};
use super::hand::{Hand, Spot};
use super::im::Im;
use super::library::{self, Draft, MapEntry, State, Unsaved};
use super::palette::{self, Make};
use super::shelf::Shelf;
use super::stage::Stage;
use super::studio::Studio;
use super::tools::{Editor, Link, Mods, Tool};
use super::work::{Resumed, Work};
use crate::ui::kit::*;
use godot::classes::DisplayServer;
use godot::global::Key;
use godot::prelude::*;
use std::path::{Path, PathBuf};
use tumblefire_core::maps::{self, encode_share, limits, validate_fully};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;

/// What the rest of the game has to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Back to the menu.
    Leave,
    /// A room in this process. When testing, Escape leads straight back here.
    Play {
        map: Box<MapDef>,
        bots: u8,
        level: Option<BotLevel>,
        test: bool,
    },
    /// A private room on the server.
    Host(Box<MapDef>),
    /// Choose a file to read from, or to write this map to.
    OpenFile,
    SaveFile {
        name: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Shelf,
    Edit,
}

/// Something that wants an answer first.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    /// Leaving a map that has changed.
    Unsaved,
    Delete {
        id: String,
        name: String,
    },
    /// The code of the map with this name.
    Share {
        name: String,
        code: String,
    },
    Import {
        error: Option<String>,
    },
    /// After a crash.
    Recover(Box<Unsaved>),
    /// How to test.
    Bots,
}

/// Text that is being typed, and what for.
#[derive(Clone, Debug, PartialEq)]
pub enum Typing {
    Field(Id),
    /// Width, height and kill margin of the map.
    Size(usize),
    Name,
    Rename(String),
    Code,
}

/// A text field that should appear.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub what: Typing,
    pub at: Rect2,
    pub text: String,
    pub max: usize,
    pub size: i32,
}

pub const TOP: f32 = 84.0;
pub const LEFT: Rect2 = rect(16.0, TOP + 16.0, 300.0, H - TOP - 32.0);
pub const RIGHT: Rect2 = rect(W - 396.0, TOP + 16.0, 380.0, H - TOP - 32.0);
/// What is free for the map.
const VIEW: Rect2 = rect(330.0, TOP + 10.0, W - 330.0 - 410.0, H - TOP - 70.0);

/// Pixels that count as hitting something.
const REACH: f32 = 11.0;
const AUTOSAVE_SECONDS: f64 = 2.0;
pub const STEPS: [f32; 5] = [0.1, 0.25, 0.5, 1.0, 2.0];

pub struct Desk {
    pub ed: Editor,
    pub stage: Stage,
    pub studio: Studio,
    pub im: Im,
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    pub shelf: Shelf,
    pub work: Work,
    pub report: Report,
    checked: Option<u64>,
    /// Result of the thorough check, for this revision.
    vetted: Option<(u64, Result<(), String>)>,
    pub bots: u8,
    pub level: BotLevel,
    pub asks: Vec<Ask>,
    /// The field that is on the screen now.
    pub typing: Option<Typing>,
    pub orders: Vec<Order>,
    /// Message, whether it is bad news, and its age.
    pub toast: Option<(String, bool, f32)>,
    autosaved: u64,
    autosave_in: f64,
    /// The last one did not work, and the player knows.
    autosave_fails: bool,
    /// Whether the player has been asked about unsaved work since the workshop opened.
    pub asked: bool,
    hand: Hand,
    pub mods: Mods,
    pub notes_scroll: usize,
    pub fields_scroll: f32,
    /// The last tool taken from each group with its number.
    pub cycle: [usize; 9],
}

impl Desk {
    pub fn new(parent: &Gd<Node>) -> Self {
        let mut desk = Self {
            ed: Editor::new(palette::blank()),
            stage: Stage::new(parent.clone()),
            studio: Studio::new(parent),
            im: Im::default(),
            screen: Screen::Shelf,
            dialog: None,
            shelf: Shelf::default(),
            work: Work::new(library::library()),
            report: Report::default(),
            checked: None,
            vetted: None,
            bots: 2,
            level: BotLevel::Medium,
            asks: vec![],
            typing: None,
            orders: vec![],
            toast: None,
            autosaved: 0,
            autosave_in: AUTOSAVE_SECONDS,
            autosave_fails: false,
            asked: false,
            hand: Hand::default(),
            mods: Mods::default(),
            notes_scroll: 0,
            fields_scroll: 0.0,
            cycle: [0; 9],
        };
        desk.refresh_shelf();
        desk
    }

    /// The workshop opens, from the menu.
    pub fn opened(&mut self) {
        self.refresh_shelf();
        self.asked = false;
        self.ask_about_unsaved();
    }

    /// Asks what is to become of work that was never saved, one after the other. Whoever does not
    /// answer is asked again the next time that the workshop opens.
    pub fn ask_about_unsaved(&mut self) {
        if self.screen != Screen::Shelf || self.dialog.is_some() || self.asked {
            return;
        }
        let (work, broken) = self.work.unsaved();
        self.dialog = work.map(|w| Dialog::Recover(Box::new(w)));
        if let Some(id) = broken.into_iter().next() {
            self.shelf.picked = Some(id);
            self.refresh_shelf();
            self.complain("Something that was never saved cannot be read. It is among your maps");
        }
    }
    /// Goes on with it.
    pub fn resume(&mut self, unsaved: &Unsaved) {
        self.dialog = None;
        match self.work.resume(unsaved) {
            Err(e) => self.complain(&e),
            Ok(Resumed::Going(map)) => self.show(map),
            Ok(Resumed::Copy(map)) => {
                self.show(map);
                self.tell("Your maps have a different version of it, so this is a new one");
            }
            Ok(Resumed::Shelved(id)) => {
                self.refresh_shelf();
                self.shelf.picked = Some(id.clone());
                self.edit_from_library(&id);
            }
        }
    }
    pub fn throw_away(&mut self, unsaved: &Unsaved) {
        self.dialog = None;
        match self.work.forget(unsaved) {
            Ok(()) => self.ask_about_unsaved(),
            Err(e) => self.complain(&e),
        }
    }

    // ------------------------------------------------------------ the map at hand

    pub fn dirty(&self) -> bool {
        self.screen == Screen::Edit && self.work.dirty(self.ed.map())
    }

    /// Starts editing. `open`: where it is in the library.
    fn edit(&mut self, map: MapDef, open: Option<String>) {
        self.work.begin(&map, open);
        self.show(map);
    }
    /// Puts a map on the table.
    fn show(&mut self, map: MapDef) {
        let snap = (self.ed.snap, self.ed.step, self.ed.mirror);
        let clipboard = self.ed.clipboard.take();
        self.ed = Editor::new(map);
        self.ed.clipboard = clipboard;
        (self.ed.snap, self.ed.step, self.ed.mirror) = snap;
        self.checked = None;
        self.vetted = None;
        // If it exists only here, it is worth keeping already.
        self.autosaved = 0;
        self.screen = Screen::Edit;
        self.dialog = None;
        self.stage.stop();
        self.stage.hide();
        self.fit(true);
    }
    /// A new map that starts out as a copy of another one.
    pub fn edit_copy(&mut self, mut map: MapDef) {
        map.name = self.work.lib.free_name(&map.name);
        self.edit(map, None);
    }
    /// One of the player's own maps.
    pub fn edit_from_library(&mut self, id: &str) {
        match self.work.lib.open_draft(id) {
            Err(e) => self.complain(&e),
            Ok(Draft { map, missing: 0 }) => self.edit(map, Some(id.into())),
            // Saving would replace what is missing here.
            Ok(Draft { map, missing }) => {
                self.edit_copy(map);
                self.complain(&format!(
                    "There is too much on that map. This is a copy without {missing} things of it"
                ));
            }
        }
    }

    pub fn fit(&mut self, at_once: bool) {
        self.stage.fit(self.ed.map(), VIEW, at_once);
    }

    /// Writes the map into the library, finished or not.
    pub fn save(&mut self) -> bool {
        self.ed.finish_gesture();
        let map = self.ed.map().clone();
        match self.work.save(&map) {
            Err(e) => {
                self.complain(&e);
                false
            }
            Ok(id) => {
                self.studio.portrait(&format!("map:{id}"), &id, &map);
                self.shelf.picked = Some(id);
                self.autosaved = self.ed.doc.rev();
                self.check();
                let done = self.report.playable();
                self.tell(if done { "Saved" } else { "Saved as a draft: not playable yet" });
                true
            }
        }
    }

    pub fn check(&mut self) {
        let rev = self.ed.doc.rev();
        if self.checked != Some(rev) {
            self.checked = Some(rev);
            self.report = check(self.ed.map());
        }
    }

    /// Whether the map can be played; if not, says why and shows where.
    pub fn vet(&mut self) -> bool {
        self.ed.finish_gesture();
        self.check();
        if let Some(note) = self.report.first_error() {
            let (text, items) = (note.text.clone(), note.items.clone());
            self.show_items(items);
            self.complain(&format!("Not playable yet. {text}"));
            return false;
        }
        let rev = self.ed.doc.rev();
        if self.vetted.as_ref().is_none_or(|v| v.0 != rev) {
            let result = validate_fully(self.ed.map()).map_err(|e| e.to_string());
            self.vetted = Some((rev, result));
        }
        match self.vetted.clone() {
            Some((_, Err(e))) => {
                self.complain(&format!("Not playable: {e}"));
                false
            }
            _ => true,
        }
    }

    /// Selects what a problem is about and makes sure that it can be seen.
    pub fn show_items(&mut self, items: super::model::Selection) {
        if items.is_empty() {
            return;
        }
        self.ed.take_tool(Tool::Select);
        self.ed.doc.select(items.clone());
        if let Some((lo, hi)) = super::model::bounds_of(self.ed.map(), &items) {
            let mid = lo.lerp(hi, 0.5);
            if !VIEW.grow(-60.0).contains_point(self.stage.camera.to_screen(mid)) {
                self.stage.look_at(mid);
            }
        }
    }

    pub fn test(&mut self) {
        if self.vet() {
            self.stage.stop();
            self.write_autosave();
            let map = Box::new(self.ed.map().clone());
            let (bots, level) = (self.bots, Some(self.level));
            self.orders.push(Order::Play { map, bots, level, test: true });
        }
    }
    pub fn simulate(&mut self) {
        if self.stage.running() {
            self.stage.stop();
            return;
        }
        self.ed.escape();
        if !self.stage.start(self.ed.map()) {
            self.complain("This map is too broken for that");
        }
    }
    pub fn share(&mut self) {
        if self.vet() {
            let map = self.ed.map();
            self.dialog = Some(Dialog::Share { name: map.name.clone(), code: encode_share(map) });
            self.copy_code();
        }
    }
    /// Puts the code of the open dialog on the clipboard.
    pub fn copy_code(&mut self) {
        if let Some(Dialog::Share { code, .. }) = &self.dialog {
            DisplayServer::singleton().clipboard_set(code);
            self.tell("The code is on the clipboard");
        }
    }

    /// Back to the library, unless something would be lost.
    pub fn close(&mut self) {
        self.stage.stop();
        self.ed.cancel();
        if self.dirty() {
            self.dialog = Some(Dialog::Unsaved);
        } else {
            self.leave_map();
        }
    }
    /// Its changes are saved, or not wanted.
    pub fn leave_map(&mut self) {
        self.work.end();
        self.screen = Screen::Shelf;
        self.dialog = None;
        self.stage.stop();
        self.stage.hide();
        self.refresh_shelf();
        self.ask_about_unsaved();
    }

    // ------------------------------------------------------------ messages

    pub fn tell(&mut self, text: &str) {
        self.toast = Some((text.into(), false, 0.0));
    }
    pub fn complain(&mut self, text: &str) {
        self.im.sounds.push("ui_back");
        self.toast = Some((text.into(), true, 0.0));
    }

    // ------------------------------------------------------------ the library

    pub fn refresh_shelf(&mut self) {
        self.shelf.entries = self.work.lib.list();
        for e in &self.shelf.entries {
            if let Some(jpeg) = &e.thumbnail {
                let key = format!("map:{}", e.id);
                if !self.studio.pictures.contains_key(&key) {
                    self.studio.add(&key, jpeg);
                }
            }
        }
        let known = |id: &String| self.shelf.entries.iter().any(|e: &MapEntry| e.id == *id);
        if !self.shelf.picked.as_ref().is_some_and(known) {
            self.shelf.picked = self.shelf.entries.first().map(|e| e.id.clone());
        }
    }

    /// Adds a map that came from somewhere else.
    pub fn import(&mut self, map: Result<Draft, String>) {
        let result = map.and_then(|Draft { mut map, missing }| {
            map.name = self.work.lib.free_name(&map.name);
            let id = self.work.lib.save(None, &map, None)?;
            self.studio.portrait(&format!("map:{id}"), &id, &map);
            Ok((id, map.name, missing))
        });
        match result {
            Ok((id, name, missing)) => {
                // Others are about something else, and still want an answer.
                self.dialog.take_if(|d| matches!(d, Dialog::Import { .. }));
                self.shelf.picked = Some(id);
                self.shelf.templates = false;
                self.shelf.scroll = 0;
                self.refresh_shelf();
                if missing == 0 {
                    self.tell(&format!("\"{name}\" is now one of your maps"));
                } else {
                    let what = format!("\"{name}\" is now one of your maps");
                    self.complain(&format!("{what}, but without {missing} things: too many"));
                }
            }
            Err(e) => match &mut self.dialog {
                Some(Dialog::Import { error }) => *error = Some(e),
                _ => self.complain(&e),
            },
        }
    }
    pub fn import_file(&mut self, path: &Path) {
        if self.screen == Screen::Edit {
            self.complain("Go back to your maps first");
        } else {
            self.import(library::import_file(path));
        }
    }
    /// The map that a file is to be written for: the one being edited, or the one picked.
    pub fn export_file(&mut self, path: PathBuf) {
        let map = match self.screen {
            Screen::Edit => Ok(self.ed.map().clone()),
            Screen::Shelf => {
                let id = self.shelf.picked.clone().ok_or(String::new());
                id.and_then(|id| self.work.lib.open(&id))
            }
        };
        let path = match path.extension() {
            Some(_) => path,
            None => path.with_extension(library::EXTENSION),
        };
        match map.and_then(|m| library::export_file(&path, &m, None)) {
            Ok(()) => self.tell("Exported"),
            Err(e) => self.complain(&e),
        }
    }

    /// `--editor-map`: a built-in map, a file, or a code.
    pub fn open_by_name(&mut self, what: &str) {
        if let Some(map) = maps::all().into_iter().find(|m| maps::slug(&m.name) == what) {
            self.edit_copy(map);
        } else if what == "blank" {
            self.edit_copy(palette::blank());
        } else if what.starts_with("TFM") {
            match library::import_code(what) {
                Ok(map) => self.edit_copy(map),
                Err(e) => self.complain(&e),
            }
        } else if self.work.lib.open(what).is_ok() {
            self.edit_from_library(what);
        } else {
            match library::import_file(Path::new(what)) {
                Ok(draft) => self.edit_copy(draft.map),
                Err(e) => self.complain(&e),
            }
        }
    }

    // ------------------------------------------------------------ typing

    pub fn ask(&mut self, what: Typing, at: Rect2, text: String, max: usize, size: i32) {
        self.asks.push(Ask { what, at, text, max, size });
    }
    pub fn typed(&mut self, what: Typing, text: &str) {
        let number = || {
            let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let t = t.replace(',', ".");
            let t = t.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.');
            t.parse::<f32>().ok().filter(|v| v.is_finite())
        };
        match what {
            Typing::Field(id) => {
                if let Some(v) = number() {
                    self.ed.doc.pause();
                    self.ed.set(id, Value::Number(v));
                    self.ed.doc.pause();
                }
            }
            Typing::Size(which) => {
                if let Some(v) = number() {
                    self.set_size(which, v);
                    self.ed.doc.pause();
                }
            }
            Typing::Name => self.ed.set_map(None, |m| rename(m, text)),
            Typing::Rename(id) => {
                if !text.trim().is_empty() {
                    if let Err(e) = self.work.lib.rename(&id, text.trim()) {
                        self.complain(&e);
                    }
                    self.refresh_shelf();
                }
            }
            Typing::Code => {
                if !text.trim().is_empty() {
                    let map = library::import_code(text);
                    self.import(map.map(|map| Draft { map, missing: 0 }));
                }
            }
        }
    }
    /// Width, height, or kill margin of the arena.
    pub fn set_size(&mut self, which: usize, v: f32) {
        let clamp = |v: f32, r: std::ops::RangeInclusive<f32>| v.clamp(*r.start(), *r.end());
        self.ed.set_map(Some("arena"), |m| match which {
            0 => m.half_size.x = clamp(v / 2.0, limits::HALF_WIDTH),
            1 => m.half_size.y = clamp(v / 2.0, limits::HALF_HEIGHT),
            _ => m.kill_margin = clamp(v, limits::KILL_MARGIN),
        });
    }

    // ------------------------------------------------------------ frame

    pub fn update(&mut self, dt: f64) {
        for (id, jpeg) in self.studio.update() {
            // Not worth a message if that fails.
            let _ = self.work.lib.set_thumbnail(&id, &jpeg);
        }
        if let Some(t) = &mut self.toast {
            t.2 += dt as f32;
        }
        self.toast = self.toast.take().filter(|t| t.2 < if t.1 { 6.0 } else { 3.0 });
        if self.screen != Screen::Edit {
            return;
        }
        if let Some(text) = self.ed.say.take() {
            self.complain(&text);
        }
        self.check();
        let half = self.ed.map().half_size;
        self.stage.update(dt, self.ed.map(), self.ed.doc.rev());
        if half != self.ed.map().half_size {
            self.fit(false);
        }
        self.autosave_in -= dt;
        if self.autosave_in <= 0.0 && !self.ed.busy() {
            self.autosave_in = AUTOSAVE_SECONDS;
            if self.autosaved != self.ed.doc.rev() && self.dirty() {
                self.write_autosave();
            }
        }
    }

    pub fn write_autosave(&mut self) {
        if !self.dirty() {
            return;
        }
        let result = self.work.autosave(self.ed.map());
        if result.is_ok() {
            self.autosaved = self.ed.doc.rev();
        }
        let news = result.is_err() && !self.autosave_fails;
        self.autosave_fails = result.is_err();
        if let (true, Err(e)) = (news, result) {
            self.complain(&format!("Your changes are not safe if the game ends now. {e}"));
        }
    }

    // ------------------------------------------------------------ mouse and keys

    pub fn reach(&self) -> f32 {
        REACH / self.stage.camera.zoom
    }
    fn world(&self, at: V2) -> tumblefire_core::Vec2 {
        self.stage.camera.to_world(at)
    }

    fn on_map(&self, at: V2) -> bool {
        self.screen == Screen::Edit && self.dialog.is_none() && !self.im.covers(at)
    }

    fn spot(&self, at: V2) -> Spot {
        Spot { at: self.world(at), reach: self.reach(), free: self.on_map(at) }
    }

    pub fn mouse_moved(&mut self, at: V2, by: V2) {
        self.im.moved(at);
        if self.hand.panning() {
            self.stage.pan(by);
        } else {
            let (spot, still) = (self.spot(at), self.stage.running());
            self.hand.moved(&mut self.ed, spot, self.mods, still);
        }
    }
    pub fn mouse_button(&mut self, at: V2, down: bool, double: bool) {
        let spot = self.spot(at);
        if !down {
            self.hand.release(&mut self.ed, &mut self.im, at, spot, self.mods);
        } else if self.stage.running() && spot.free && !self.im.holds() {
            self.im.moved(at);
            self.stage.stop();
        } else {
            self.hand.press(&mut self.ed, &mut self.im, at, spot, self.mods, double);
        }
    }
    pub fn pan(&mut self, at: V2, on: bool) {
        self.hand.pan(on, self.spot(at));
    }
    /// Nothing is held any more, neither buttons nor keys.
    pub fn let_go(&mut self) {
        self.hand.let_go(&mut self.ed, &mut self.im);
        self.mods = Mods::default();
    }
    pub fn wheel(&mut self, at: V2, steps: f32) {
        if self.on_map(at) {
            self.stage.zoom(at, 1.15f32.powf(-steps));
        } else {
            self.im.wheel += steps;
        }
    }

    pub fn take(&mut self, tool: Tool) {
        self.stage.stop();
        self.ed.take_tool(tool);
    }

    /// Returns whether the key meant anything.
    pub fn key(&mut self, key: Key, repeat: bool) -> bool {
        let Mods { shift, ctrl, alt } = self.mods;
        if self.dialog.is_some() {
            return self.dialog_key(key);
        }
        if self.screen == Screen::Shelf {
            return self.shelf_key(key);
        }
        if key == Key::ESCAPE {
            if self.stage.running() {
                self.stage.stop();
            } else if !self.ed.escape() {
                self.close();
            }
            return true;
        }
        if ctrl {
            match key {
                Key::Z if shift => drop(self.ed.redo()),
                Key::Z => drop(self.ed.undo()),
                Key::Y => drop(self.ed.redo()),
                Key::C => drop(self.ed.copy()),
                Key::X => self.ed.cut_out(),
                Key::V => {
                    let at = if self.on_map(self.im.mouse) {
                        self.world(self.im.mouse)
                    } else {
                        self.stage.camera.center
                    };
                    self.ed.paste(at);
                }
                Key::D => self.ed.duplicate(),
                Key::A => self.ed.select_all(),
                Key::S if !repeat => drop(self.save()),
                _ => return false,
            }
            self.stage.stop();
            return true;
        }
        // Everything else is better not done by accident.
        let arrow = match key {
            Key::LEFT => Some(vec2(-1.0, 0.0)),
            Key::RIGHT => Some(vec2(1.0, 0.0)),
            Key::UP => Some(vec2(0.0, -1.0)),
            Key::DOWN => Some(vec2(0.0, 1.0)),
            _ => None,
        };
        if let Some(dir) = arrow {
            let by = if shift {
                1.0
            } else if alt {
                0.05
            } else {
                self.ed.step
            };
            self.stage.stop();
            self.ed.nudge(dir * by);
            return true;
        }
        if repeat {
            return false;
        }
        let turn = std::f32::consts::PI / 12.0;
        match key {
            Key::DELETE | Key::BACKSPACE => self.ed.delete(),
            Key::ENTER | Key::KP_ENTER => self.ed.finish_shape(),
            Key::SPACE => self.simulate(),
            Key::T | Key::F5 => self.test(),
            Key::V => self.take(Tool::Select),
            Key::G => self.ed.snap = !self.ed.snap,
            Key::BRACKETLEFT => self.coarser(-1),
            Key::BRACKETRIGHT => self.coarser(1),
            Key::M if shift => self.ed.copy_across(),
            Key::M => self.ed.mirror = !self.ed.mirror,
            Key::F => self.ed.flip(),
            Key::R => self.ed.turn_by(if shift { -turn } else { turn }),
            Key::KEY_0 | Key::HOME => self.fit(false),
            Key::EQUAL | Key::PLUS | Key::KP_ADD => self.stage.zoom(VIEW.center(), 1.2),
            Key::MINUS | Key::KP_SUBTRACT => self.stage.zoom(VIEW.center(), 1.0 / 1.2),
            _ => {
                let digit = key.ord() - Key::KEY_1.ord();
                if let Some((_, makes)) =
                    usize::try_from(digit).ok().and_then(|d| palette::GROUPS.get(d))
                {
                    self.next_of_group(digit as usize, makes);
                } else if let Some((tool, _)) = SHORTCUTS.iter().find(|s| s.1 == key) {
                    self.take(*tool);
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// The number of a group goes through its tools.
    fn next_of_group(&mut self, group: usize, makes: &[Make]) {
        let now = makes.iter().position(|m| self.ed.tool == Tool::Make(*m));
        let next = now.map_or(self.cycle[group], |i| (i + 1) % makes.len());
        self.cycle[group] = next;
        self.take(Tool::Make(makes[next]));
    }

    pub fn coarser(&mut self, by: i32) {
        let now = STEPS.iter().position(|s| *s == self.ed.step).unwrap_or(2) as i32;
        self.ed.step = STEPS[(now + by).clamp(0, STEPS.len() as i32 - 1) as usize];
        self.ed.snap = true;
    }

    pub fn state_of(entry: &MapEntry) -> (&'static str, u32) {
        match entry.state {
            State::Ready => ("READY", GREEN),
            State::Draft(_) => ("DRAFT", YELLOW),
            State::Broken(_) => ("BROKEN", RED),
        }
    }
}

/// Tools with a key of their own, besides the number of their group.
pub const SHORTCUTS: [(Tool, Key); 14] = [
    (Tool::Make(Make::Block), Key::B),
    (Tool::Make(Make::Ledge), Key::L),
    (Tool::Make(Make::Slope), Key::S),
    (Tool::Make(Make::Polygon), Key::P),
    (Tool::Make(Make::Crate), Key::C),
    (Tool::Make(Make::Explosive), Key::X),
    (Tool::Make(Make::Mover), Key::O),
    (Tool::Make(Make::Lava), Key::A),
    (Tool::Make(Make::Pad), Key::J),
    (Tool::Make(Make::Spawn), Key::Y),
    (Tool::Link(Link::Pin), Key::N),
    (Tool::Link(Link::Rope), Key::E),
    (Tool::Link(Link::Glue), Key::U),
    (Tool::Link(Link::Wire), Key::W),
];

pub fn shortcut(tool: Tool) -> Option<String> {
    let (_, key) = SHORTCUTS.iter().find(|s| s.0 == tool)?;
    char::from_u32(key.ord() as u32).map(String::from)
}

/// Names have a length, and no spaces around them.
fn rename(map: &mut MapDef, name: &str) {
    let mut probe = MapDef { name: name.into(), ..Default::default() };
    super::model::sanitize(&mut probe);
    map.name = probe.name.trim().into();
}
