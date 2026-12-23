//! The map workshop: a library of one's own maps, and an editor for them.
//!
//! Free of Godot types, and tested without it:
//! * [`model`] - what can be done to a map; [`doc`] - selection, undo and redo.
//! * [`tools`] - what clicks, drags and commands mean.
//! * [`palette`] - the things to place; [`fields`] - what can be set about them.
//! * [`check`] - what is wrong with a map; [`library`] - the files; [`work`] - what is not saved yet.
//! * [`hand`] - who the mouse is talking to.
//!
//! On the screen:
//! * [`desk`] - what is open, and where input goes.
//! * [`stage`] - the map, drawn by the game's arena; [`studio`] - pictures of maps and things.
//! * [`overlay`], [`panels`], [`shelf`], [`signs`] - drawing; [`im`] - buttons and such.
//!
//! [`Workshop`] is the node around all that. `game_root` hands it input, and carries out the
//! [`Order`]s that come back.
//!
//! To let players choose from their maps elsewhere: [`library::list`] and [`library::load`].
//!
//! A new kind of element needs an entry in [`palette::Make`] (name, icon group, what it is like
//! when new) and its fields in [`fields`]; pictures, placing, moving, mirroring, undo and checks
//! follow. Only a new list in `MapDef` needs a new [`model::Item`].

pub mod check;
mod desk;
pub mod doc;
pub mod fields;
mod hand;
mod im;
pub mod library;
pub mod model;
mod overlay;
pub mod palette;
mod panels;
mod shelf;
mod signs;
mod stage;
mod studio;
#[cfg(test)]
mod tests;
pub mod tools;
mod work;

use crate::ui::Ctx;
use crate::ui::kit::*;
use desk::{Ask, Desk, Screen, Typing};
use godot::classes::control::MouseFilter;
use godot::classes::{
    CanvasLayer, Control, FileDialog, InputEvent, InputEventJoypadButton, InputEventJoypadMotion,
    InputEventKey, InputEventMouseButton, InputEventMouseMotion, LineEdit, Os, file_dialog, os,
};
use godot::global::{Key, KeyModifierMask, MouseButton};
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

pub use desk::Order;

pub struct Workshop {
    desk: Rc<RefCell<Desk>>,
    layer: Gd<CanvasLayer>,
    root: Gd<Control>,
    /// Where text is being typed.
    field: Option<(Gd<LineEdit>, Typing)>,
    /// Enter was pressed in it.
    entered: Rc<Cell<bool>>,
    files: Gd<FileDialog>,
    /// Chosen there, and whether to write it.
    chosen: Rc<RefCell<Option<(PathBuf, bool)>>>,
    open: bool,
}

impl Workshop {
    pub fn new(parent: &Gd<Node>, ctx: &Ctx) -> Self {
        // Above the map, which is in the world like the arena of the game.
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(9);
        layer.set_name("Workshop");
        parent.clone().add_child(&layer);
        let desk = Rc::new(RefCell::new(Desk::new(parent)));
        let mut root = Control::new_alloc();
        root.set_theme(&ctx.theme);
        root.set_size(v2(W, H));
        // What gets here has nowhere else to go.
        root.set_mouse_filter(MouseFilter::STOP);
        layer.add_child(&root);
        let d = desk.clone();
        drawn(ctx, &root, move |pen| draw(&mut d.borrow_mut(), pen));

        let mut files = FileDialog::new_alloc();
        files.set_access(file_dialog::Access::FILESYSTEM);
        files.set_use_native_dialog(true);
        files.add_filter_ex(&format!("*.{}, *.txt", library::EXTENSION)).description("Maps").done();
        root.add_child(&files);
        let documents = Os::singleton().get_system_dir(os::SystemDir::DOCUMENTS);
        files.set_current_dir(&documents);
        let chosen: Rc<RefCell<Option<(PathBuf, bool)>>> = Rc::default();
        let (c, me) = (chosen.clone(), files.clone());
        files.signals().file_selected().connect(move |path| {
            let write = me.get_file_mode() == file_dialog::FileMode::SAVE_FILE;
            *c.borrow_mut() = Some((PathBuf::from(path.to_string()), write));
        });
        let c = chosen.clone();
        if let Some(window) = parent.clone().get_window() {
            window.signals().files_dropped().connect(move |paths| {
                if let Some(path) = paths.get(0) {
                    *c.borrow_mut() = Some((PathBuf::from(path.to_string()), false));
                }
            });
        }
        let mut out = Self {
            desk,
            layer,
            root,
            field: None,
            entered: Rc::default(),
            files,
            chosen,
            open: false,
        };
        out.layer.set_visible(false);
        out.files.hide();
        out
    }

    /// Appears, as it was left.
    pub fn show(&mut self) {
        self.open = true;
        self.layer.set_visible(true);
        self.desk.borrow_mut().opened();
    }
    pub fn hide(&mut self) {
        self.stop_typing(false);
        self.open = false;
        self.layer.set_visible(false);
        let mut desk = self.desk.borrow_mut();
        // Whatever is held now is released elsewhere.
        desk.let_go();
        desk.stage.hide();
        drop(desk);
        self.chosen.take();
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    /// `--editor-map`
    pub fn open_map(&mut self, what: &str) {
        self.desk.borrow_mut().open_by_name(what);
    }
    /// The game is about to end: nothing gets lost.
    pub fn shut_down(&mut self) {
        self.stop_typing(true);
        let mut desk = self.desk.borrow_mut();
        desk.let_go();
        desk.write_autosave();
    }

    /// Once per frame while open.
    pub fn update(&mut self, dt: f64) -> (Vec<Order>, Vec<&'static str>) {
        if let Some((path, write)) = self.chosen.take() {
            let mut desk = self.desk.borrow_mut();
            if write { desk.export_file(path) } else { desk.import_file(&path) }
        }
        if self.entered.take() {
            self.stop_typing(true);
        }
        let asks = std::mem::take(&mut self.desk.borrow_mut().asks);
        for ask in asks {
            self.start_typing(ask);
        }
        let (mut orders, sounds) = {
            let mut desk = self.desk.borrow_mut();
            desk.update(dt);
            (std::mem::take(&mut desk.orders), std::mem::take(&mut desk.im.sounds))
        };
        orders.retain(|order| match order {
            Order::OpenFile => {
                self.files.set_file_mode(file_dialog::FileMode::OPEN_FILE);
                self.files.popup_file_dialog();
                false
            }
            Order::SaveFile { name } => {
                self.files.set_file_mode(file_dialog::FileMode::SAVE_FILE);
                self.files.set_current_file(&format!("{name}.{}", library::EXTENSION));
                self.files.popup_file_dialog();
                false
            }
            _ => true,
        });
        (orders, sounds)
    }

    // ------------------------------------------------------------ typing

    fn start_typing(&mut self, ask: Ask) {
        self.stop_typing(true);
        let root = self.root.clone();
        let mut edit = line_edit(&root, ask.at, &ask.text, ask.max, ask.size);
        // Set again, as it grows to fit its margins.
        edit.set_size(ask.at.size);
        edit.grab_focus();
        edit.select_all();
        let entered = self.entered.clone();
        entered.set(false);
        edit.signals().text_submitted().connect(move |_| entered.set(true));
        self.desk.borrow_mut().typing = Some(ask.what.clone());
        self.field = Some((edit, ask.what));
    }
    fn stop_typing(&mut self, keep: bool) {
        let Some((mut edit, what)) = self.field.take() else { return };
        let text = edit.get_text().to_string();
        edit.queue_free();
        let mut desk = self.desk.borrow_mut();
        desk.typing = None;
        if keep {
            desk.typed(what, &text);
        }
    }

    // ------------------------------------------------------------ input

    /// Gets everything while open. Returns false for what is to go on to Godot's controls.
    pub fn input(&mut self, event: &Gd<InputEvent>) -> bool {
        if self.files.is_visible() {
            return false;
        }
        let pad = event.clone().try_cast::<InputEventJoypadButton>().is_ok()
            || event.clone().try_cast::<InputEventJoypadMotion>().is_ok();
        if pad {
            return true;
        }
        if let Ok(e) = event.clone().try_cast::<InputEventMouseMotion>() {
            let mut desk = self.desk.borrow_mut();
            desk.mods = mods(e.get_modifiers_mask());
            desk.mouse_moved(e.get_position(), e.get_relative());
            return self.field.is_none();
        }
        if let Ok(e) = event.clone().try_cast::<InputEventMouseButton>() {
            let (at, down) = (e.get_position(), e.is_pressed());
            if let Some((edit, _)) = &self.field {
                if edit.get_rect().contains_point(at) {
                    return false;
                }
                if down {
                    self.stop_typing(true);
                }
            }
            let mut desk = self.desk.borrow_mut();
            desk.mods = mods(e.get_modifiers_mask());
            let steps = e.get_factor().max(1.0);
            match e.get_button_index() {
                MouseButton::LEFT => desk.mouse_button(at, down, e.is_double_click()),
                MouseButton::RIGHT | MouseButton::MIDDLE => desk.pan(at, down),
                MouseButton::WHEEL_UP if down => desk.wheel(at, -steps),
                MouseButton::WHEEL_DOWN if down => desk.wheel(at, steps),
                _ => {}
            }
            return true;
        }
        if let Ok(e) = event.clone().try_cast::<InputEventKey>() {
            let key = if e.get_keycode() == Key::NONE {
                e.get_physical_keycode()
            } else {
                e.get_keycode()
            };
            if self.field.is_some() {
                if key == Key::ESCAPE && e.is_pressed() {
                    self.stop_typing(false);
                    return true;
                }
                return false;
            }
            let mut desk = self.desk.borrow_mut();
            let mut held = mods(e.get_modifiers_mask());
            // The event of a modifier itself does not have it yet.
            match key {
                Key::SHIFT => held.shift = e.is_pressed(),
                Key::CTRL | Key::META => held.ctrl = e.is_pressed(),
                Key::ALT => held.alt = e.is_pressed(),
                _ => {}
            }
            desk.mods = held;
            if e.is_pressed() {
                desk.key(key, e.is_echo());
            }
            return true;
        }
        false
    }
}

fn mods(mask: KeyModifierMask) -> tools::Mods {
    let has = |m: KeyModifierMask| mask.ord() & m.ord() != 0;
    tools::Mods {
        shift: has(KeyModifierMask::SHIFT),
        ctrl: has(KeyModifierMask::CTRL) || has(KeyModifierMask::META),
        alt: has(KeyModifierMask::ALT),
    }
}

fn draw(desk: &mut Desk, pen: &mut Pen) {
    desk.im.begin();
    let open = desk.dialog.is_none();
    desk.im.enabled = open;
    match desk.screen {
        Screen::Shelf => shelf::draw(desk, pen),
        Screen::Edit => {
            overlay::draw(desk, pen);
            panels::draw(desk, pen);
        }
    }
    // One that has just been opened waits for the next frame, or it would get the same click.
    if !open {
        desk.im.enabled = true;
        desk.im.no_tip();
        shelf::dialog(desk, pen);
    }
    shelf::toast(desk, pen);
    desk.im.end(pen);
}
