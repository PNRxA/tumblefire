//! The library page, and the dialogs.

use super::desk::{Desk, Dialog, Order, Typing};
use super::im::{Im, id};
use super::library::{MapEntry, State};
use super::palette;
use super::signs::sign;
use crate::ui::kit::*;
use crate::ui::pages::scenery;
use godot::classes::ImageTexture;
use godot::global::Key;
use godot::prelude::*;
use std::sync::OnceLock;
use tumblefire_core::maps;
use tumblefire_core::protocol::*;

const PLAY: u32 = 0x3fa655;
const PLUM: u32 = 0x6a5aa8;
const PURPLE: u32 = 0x9a5fe0;

#[derive(Default)]
pub struct Shelf {
    pub entries: Vec<MapEntry>,
    pub picked: Option<String>,
    /// Built-in maps to start from, instead of one's own.
    pub templates: bool,
    /// Rows.
    pub scroll: usize,
}

/// Maps to start from: the blank one, and all that come with the game.
fn templates() -> &'static [(String, MapDef)] {
    static ALL: OnceLock<Vec<(String, MapDef)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let own = [("blank".to_string(), palette::blank())];
        own.into_iter().chain(maps::all().into_iter().map(|m| (maps::slug(&m.name), m))).collect()
    })
}

const COLUMNS: usize = 3;
const ROWS: usize = 3;
const CARD: V2 = v2(376.0, 262.0);
const GRID: V2 = v2(70.0, 176.0);
const SIDE: Rect2 = rect(1300.0, 150.0, 560.0, 850.0);

pub fn draw(desk: &mut Desk, pen: &mut Pen) {
    scenery(pen);
    pen.fill(rect(0.0, 0.0, W, H), rgb(INK).with_alpha(0.45));

    let back = rect(40.0, 34.0, 76.0, 66.0);
    if desk.im.toy(pen, id("leave"), back, PLUM, true, false, |pen, c| {
        sign(pen, "back", c, 18.0, rgb(CREAM), rgb(PLUM))
    }) {
        desk.orders.push(Order::Leave);
    }
    desk.im.explain(id("leave"), back, "Main menu", "", "Esc");
    let style = display(52.0, rgb(CREAM)).outline(7.0).left();
    pen.text("MAP WORKSHOP", v2(146.0, 68.0), style);

    for (i, label) in ["YOUR MAPS", "START FROM"].into_iter().enumerate() {
        let r = rect(610.0 + i as f32 * 232.0, 40.0, 220.0, 56.0);
        let on = desk.shelf.templates == (i == 1);
        let color = if on { ORANGE } else { PLUM };
        if desk.im.toy(pen, id(("tab", i)), r, color, true, on, |pen, c| {
            pen.text(label, c, display(23.0, rgb(CREAM)))
        }) {
            desk.shelf.templates = i == 1;
            desk.shelf.scroll = 0;
        }
    }
    if desk.im.text_button(
        pen,
        id("import"),
        rect(1300.0, 40.0, 270.0, 56.0),
        PURPLE,
        true,
        "PASTE A CODE",
    ) {
        desk.dialog = Some(Dialog::Import { error: None });
    }
    desk.im.explain(
        id("import"),
        rect(1300.0, 40.0, 270.0, 56.0),
        "Import",
        "A map that somebody has sent you, as a code or a file.",
        "Ctrl V",
    );
    if desk.im.text_button(pen, id("new"), rect(1590.0, 40.0, 270.0, 56.0), PLAY, true, "+ NEW MAP")
    {
        return desk.edit_copy(palette::blank());
    }

    let count = if desk.shelf.templates { templates().len() } else { desk.shelf.entries.len() };
    let rows = count.div_ceil(COLUMNS);
    let last = rows.saturating_sub(ROWS);
    if desk.im.wheel != 0.0 && desk.dialog.is_none() {
        desk.shelf.scroll = (desk.shelf.scroll as i32 + desk.im.wheel as i32).max(0) as usize;
    }
    desk.shelf.scroll = desk.shelf.scroll.min(last);
    if desk.shelf.templates {
        starters(desk, pen);
    } else if count == 0 {
        empty(desk, pen);
    } else {
        own(desk, pen);
    }
    if last > 0 {
        let track =
            rect(GRID.x + 3.0 * (CARD.x + 20.0) + 2.0, GRID.y, 12.0, 3.0 * (CARD.y + 18.0) - 18.0);
        pen.round(track, 6.0, rgb(INK).with_alpha(0.6));
        let h = track.size.y * ROWS as f32 / rows as f32;
        let y = track.position.y + (track.size.y - h) * desk.shelf.scroll as f32 / last as f32;
        pen.round(rect(track.position.x, y, 12.0, h), 6.0, rgb(LILAC));
        for (up, y, able) in [
            (true, track.position.y - 34.0, desk.shelf.scroll > 0),
            (false, track.position.y + track.size.y + 6.0, desk.shelf.scroll < last),
        ] {
            let r = rect(track.position.x - 11.0, y, 34.0, 28.0);
            let act = desk.im.act_if(id(("scroll", up)), r, able);
            let c = r.position + r.size / 2.0;
            let d = if up { -7.0 } else { 7.0 };
            let color = if able {
                mix(rgb(LILAC), rgb(YELLOW), act.hover)
            } else {
                rgb(GREY).with_alpha(0.4)
            };
            pen.poly(&[c + v2(0.0, d), c + v2(-10.0, -d), c + v2(10.0, -d)], color);
            if act.clicked {
                desk.shelf.scroll = if up { desk.shelf.scroll - 1 } else { desk.shelf.scroll + 1 };
            }
        }
    }
}

/// Where the i-th card is, if it can be seen.
fn cell(i: usize, scroll: usize) -> Option<Rect2> {
    let row = (i / COLUMNS).checked_sub(scroll).filter(|r| *r < ROWS)?;
    let at = v2((i % COLUMNS) as f32 * (CARD.x + 20.0), row as f32 * (CARD.y + 18.0));
    Some(Rect2::new(GRID + at, CARD))
}

/// A picture with a name. Returns what `Im::act` does.
#[allow(clippy::too_many_arguments)]
fn card(
    pen: &mut Pen,
    im: &mut Im,
    me: u64,
    r: Rect2,
    picture: Option<&Gd<ImageTexture>>,
    name: &str,
    chosen: bool,
    chip: Option<(&str, u32)>,
) -> bool {
    let act = im.act(me, r);
    let lift = v2(0.0, -4.0 * act.hover + 4.0 * act.press);
    let low = Rect2::new(r.position + v2(0.0, 8.0), r.size);
    pen.boxed(
        low,
        20.0,
        Some(rgb(0x1d1730)),
        None,
        Some((14.0, v2(0.0, 6.0), Color::BLACK.with_alpha(0.3))),
    );
    let r = Rect2::new(r.position + lift, r.size);
    let edge = if chosen { rgb(YELLOW) } else { mix(rgb(PANEL_HI), rgb(CREAM), act.hover * 0.7) };
    pen.boxed(r, 20.0, Some(rgb(PANEL)), Some((4.0, edge)), None);
    let photo = rect(
        r.position.x + 10.0,
        r.position.y + 10.0,
        r.size.x - 20.0,
        (r.size.x - 20.0) * 9.0 / 16.0,
    );
    match picture {
        Some(t) => pen.image(t, photo),
        None => {
            pen.fill(photo, rgb(NIGHT));
            let icon = if chip.is_some_and(|c| c.1 == RED) { "skull" } else { "hourglass" };
            sign(pen, icon, photo.position + photo.size / 2.0, 22.0, rgb(GREY), rgb(NIGHT));
        }
    }
    let y = photo.position.y + photo.size.y + 23.0;
    let mut room = r.size.x - 36.0;
    if let Some((label, color)) = chip {
        let style = display(15.0, rgb(INK));
        let w = pen.width(label, style) + 18.0;
        let c = rect(r.position.x + r.size.x - 14.0 - w, y - 12.0, w, 25.0);
        pen.round(c, 9.0, rgb(color));
        pen.text(label, c.position + c.size / 2.0, style);
        room -= w + 10.0;
    }
    pen.text_fit(name, v2(r.position.x + 18.0, y), room, display(23.0, rgb(CREAM)).left());
    act.clicked
}

fn starters(desk: &mut Desk, pen: &mut Pen) {
    let mut chosen = None;
    for (i, (slug, map)) in templates().iter().enumerate() {
        let Some(r) = cell(i, desk.shelf.scroll) else { continue };
        let key = format!("builtin:{slug}");
        desk.studio.map(&key, || Some(map.clone()));
        let name = if i == 0 { "Blank" } else { map.name.as_str() };
        let picture = desk.studio.pictures.get(&key);
        if card(pen, &mut desk.im, id(("starter", i)), r, picture, name, false, None) {
            chosen = Some(map);
        }
    }
    let r = SIDE;
    pen.panel(r, 32.0);
    let c = r.position + v2(r.size.x / 2.0, 150.0);
    sign(pen, "copy", c, 48.0, rgb(YELLOW), rgb(PANEL));
    pen.text("PICK ONE AND MAKE IT YOURS", c + v2(0.0, 110.0), display(29.0, rgb(CREAM)));
    let text = "You get a copy to play around with. The maps of the game stay as they are.";
    pen.paragraph(text, c + v2(0.0, 185.0), r.size.x - 120.0, body(23.0, rgb(LILAC)));
    if let Some(map) = chosen {
        desk.edit_copy(map.clone());
    }
}

fn empty(desk: &mut Desk, pen: &mut Pen) {
    let r = rect(GRID.x, GRID.y, SIDE.position.x + SIDE.size.x - GRID.x, 620.0);
    pen.panel(r, 36.0);
    let c = r.position + v2(r.size.x / 2.0, 190.0);
    let look = PlayerLook { color: 2, hat: 4, ..Default::default() };
    let hop = (time() * 3.0).sin().abs() * 16.0;
    crate::ui::blob::blob(pen, c - v2(0.0, hop), 70.0, look, Default::default());
    pen.text("NOTHING HERE YET", c + v2(0.0, 140.0), display(44.0, rgb(CREAM)));
    pen.text(
        "Build an arena for your friends to fall out of.",
        c + v2(0.0, 194.0),
        body(25.0, rgb(LILAC)),
    );
    let y = c.y + 250.0;
    if desk.im.text_button(
        pen,
        id("empty new"),
        rect(c.x - 340.0, y, 320.0, 84.0),
        PLAY,
        true,
        "BLANK MAP",
    ) {
        return desk.edit_copy(palette::blank());
    }
    if desk.im.text_button(
        pen,
        id("empty copy"),
        rect(c.x + 20.0, y, 320.0, 84.0),
        BLUE,
        true,
        "START FROM ONE OF OURS",
    ) {
        desk.shelf.templates = true;
    }
}

fn own(desk: &mut Desk, pen: &mut Pen) {
    let entries = desk.shelf.entries.clone();
    for (i, e) in entries.iter().enumerate() {
        let Some(r) = cell(i, desk.shelf.scroll) else { continue };
        let key = format!("map:{}", e.id);
        if !matches!(e.state, State::Broken(_)) {
            let lib = &desk.lib;
            desk.studio.map(&key, || lib.open(&e.id).ok());
        }
        let chosen = desk.shelf.picked.as_ref() == Some(&e.id);
        let chip = (e.state != State::Ready).then(|| Desk::state_of(e));
        let picture = desk.studio.pictures.get(&key);
        if card(pen, &mut desk.im, id(("map", &e.id)), r, picture, &e.name, chosen, chip) {
            desk.shelf.picked = Some(e.id.clone());
        }
    }
    let Some(e) = entries.iter().find(|e| desk.shelf.picked.as_ref() == Some(&e.id)) else {
        return;
    };
    details(desk, pen, e);
}

fn details(desk: &mut Desk, pen: &mut Pen, e: &MapEntry) {
    let r = SIDE;
    pen.panel(r, 32.0);
    let (x, w) = (r.position.x + 28.0, r.size.x - 56.0);
    let photo = rect(x, r.position.y + 28.0, w, w * 9.0 / 16.0);
    pen.round(photo.grow(4.0), 10.0, rgb(INK));
    match desk.studio.pictures.get(&format!("map:{}", e.id)) {
        Some(t) => pen.image(t, photo),
        None => sign(pen, "skull", photo.position + photo.size / 2.0, 40.0, rgb(GREY), rgb(INK)),
    }
    let mut y = photo.position.y + photo.size.y + 40.0;
    pen.text_fit(&e.name, v2(x + 4.0, y), w, display(36.0, rgb(CREAM)).left());
    y += 38.0;
    let (text, color) = match &e.state {
        State::Ready => (ago(e.edited), LILAC),
        State::Draft(why) => (format!("Draft. {}", why), YELLOW),
        State::Broken(why) => (why.clone(), RED),
    };
    let lines = pen.wrap(&text, w - 8.0, body(20.0, rgb(color)));
    for (i, line) in lines.iter().take(2).enumerate() {
        pen.text(line, v2(x + 4.0, y + i as f32 * 25.0), body(20.0, rgb(color)).left());
    }
    y += 48.0;

    let ready = e.state == State::Ready;
    let sound = !matches!(e.state, State::Broken(_));
    let half = (w - 14.0) / 2.0;
    let open = |desk: &mut Desk| match desk.lib.open(&e.id) {
        Ok(map) => Some(map),
        Err(why) => {
            desk.complain(&why);
            None
        }
    };
    if desk.im.text_button(pen, id("edit"), rect(x, y, w, 78.0), ORANGE, sound, "EDIT")
        && let Some(map) = open(desk)
    {
        return desk.edit(map, Some(e.id.clone()));
    }
    y += 96.0;
    if desk.im.text_button(pen, id("play"), rect(x, y, half, 66.0), PLAY, ready, "PLAY VS BOTS")
        && let Some(map) = open(desk)
    {
        desk.orders.push(Order::Play { map: Box::new(map), bots: 3, level: None, test: false });
    }
    let host = rect(x + half + 14.0, y, half, 66.0);
    if desk.im.text_button(pen, id("host"), host, BLUE, ready, "HOST ONLINE")
        && let Some(map) = open(desk)
    {
        desk.orders.push(Order::Host(Box::new(map)));
    }
    desk.im.explain(id("host"), host, "Host online", "Opens a private room with this map. Friends join with its code; they need not have the map.", "");
    y += 82.0;
    if desk.im.text_button(pen, id("send"), rect(x, y, half, 54.0), PURPLE, ready, "COPY CODE")
        && let Some(map) = open(desk)
    {
        desk.dialog =
            Some(Dialog::Share { name: map.name.clone(), code: maps::encode_share(&map) });
        desk.copy_code();
    }
    let field = rect(x + half + 14.0, y, half, 54.0);
    if desk.im.text_button(pen, id("rename"), field, PLUM, sound, "RENAME") {
        desk.ask(
            Typing::Rename(e.id.clone()),
            rect(x, photo.position.y + photo.size.y + 12.0, w, 56.0),
            e.name.clone(),
            32,
            32,
        );
    }
    y += 68.0;
    if desk.im.text_button(pen, id("copy"), rect(x, y, half, 54.0), PLUM, sound, "DUPLICATE") {
        match desk.lib.duplicate(&e.id) {
            Ok(id) => desk.shelf.picked = Some(id),
            Err(why) => desk.complain(&why),
        }
        desk.shelf.scroll = 0;
        desk.refresh_shelf();
    }
    if desk.im.text_button(
        pen,
        id("delete"),
        rect(x + half + 14.0, y, half, 54.0),
        RED,
        true,
        "DELETE",
    ) {
        desk.dialog = Some(Dialog::Delete { id: e.id.clone(), name: e.name.clone() });
    }
}

fn ago(edited: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let s = now.map_or(0, |d| d.as_secs()).saturating_sub(edited);
    let (n, what) = match s {
        _ if edited == 0 => return "Nobody knows how old this is".into(),
        0..=89 => return "Changed just now".into(),
        90..=5399 => ((s + 30) / 60, "minute"),
        5400..=129_599 => ((s + 1800) / 3600, "hour"),
        _ => ((s + 43200) / 86400, "day"),
    };
    format!("Changed {n} {what}{} ago", if n == 1 { "" } else { "s" })
}

impl Desk {
    pub fn shelf_key(&mut self, key: Key) -> bool {
        match key {
            Key::ESCAPE => self.orders.push(Order::Leave),
            Key::V if self.mods.ctrl => {
                self.dialog = Some(Dialog::Import { error: None });
                self.paste_code();
            }
            _ => return false,
        }
        true
    }

    pub fn dialog_key(&mut self, key: Key) -> bool {
        match key {
            Key::ESCAPE => {
                // Whoever dismisses this can still be asked again.
                self.dialog = None;
            }
            Key::ENTER | Key::KP_ENTER if self.dialog == Some(Dialog::Bots) => self.dialog = None,
            Key::V if self.mods.ctrl && matches!(self.dialog, Some(Dialog::Import { .. })) => {
                self.paste_code();
            }
            _ => return false,
        }
        true
    }

    fn paste_code(&mut self) {
        let text = godot::classes::DisplayServer::singleton().clipboard_get().to_string();
        if text.trim().is_empty() {
            self.dialog =
                Some(Dialog::Import { error: Some("There is no text on the clipboard.".into()) });
        } else {
            self.typed(Typing::Code, &text);
        }
    }
}

// ---------------------------------------------------------------- dialogs

fn window(pen: &mut Pen, w: f32, h: f32, title: &str) -> Rect2 {
    pen.fill(rect(0.0, 0.0, W, H), rgb(0x120d20).with_alpha(0.66));
    let r = rect((W - w) / 2.0, (H - h) / 2.0, w, h);
    pen.panel(r, 32.0);
    let style = display(36.0, rgb(CREAM)).outline(3.0).outline_color(rgb(INK).with_alpha(0.35));
    let tw = pen.width(title, style) + 80.0;
    let c = v2(W / 2.0, r.position.y);
    pen.round(rect(c.x - tw / 2.0, c.y - 30.0, tw, 66.0), 22.0, rgb(ORANGE).darkened(0.42));
    pen.round(rect(c.x - tw / 2.0, c.y - 35.0, tw, 65.0), 22.0, rgb(ORANGE));
    pen.text(title, c - v2(0.0, 3.0), style);
    r
}

pub fn dialog(desk: &mut Desk, pen: &mut Pen) {
    let Some(dialog) = desk.dialog.clone() else { return };
    let say = |pen: &mut Pen, r: Rect2, y: f32, text: &str| {
        pen.paragraph(
            text,
            r.position + v2(r.size.x / 2.0, y),
            r.size.x - 100.0,
            body(24.0, rgb(CREAM)),
        );
    };
    match dialog {
        Dialog::Unsaved => {
            let r = window(pen, 760.0, 300.0, "SAVE FIRST?");
            say(pen, r, 110.0, "This map has changes that are not saved yet.");
            let y = r.position.y + 190.0;
            let x = r.position.x + 40.0;
            if desk.im.text_button(pen, id("yes"), rect(x, y, 216.0, 68.0), PLAY, true, "SAVE")
                && desk.save()
            {
                desk.leave_map();
            }
            if desk.im.text_button(
                pen,
                id("no"),
                rect(x + 232.0, y, 216.0, 68.0),
                RED,
                true,
                "THROW AWAY",
            ) {
                desk.leave_map();
            }
            if desk.im.text_button(
                pen,
                id("stay"),
                rect(x + 464.0, y, 216.0, 68.0),
                PLUM,
                true,
                "KEEP EDITING",
            ) {
                desk.dialog = None;
            }
        }
        Dialog::Delete { id: map, name } => {
            let r = window(pen, 700.0, 300.0, "DELETE?");
            say(pen, r, 110.0, &format!("\"{name}\" will be gone for good."));
            let y = r.position.y + 190.0;
            if desk.im.text_button(
                pen,
                id("no"),
                rect(r.position.x + 40.0, y, 300.0, 68.0),
                PLUM,
                true,
                "KEEP IT",
            ) {
                desk.dialog = None;
            }
            if desk.im.text_button(
                pen,
                id("yes"),
                rect(r.position.x + 360.0, y, 300.0, 68.0),
                RED,
                true,
                "DELETE",
            ) {
                desk.dialog = None;
                match desk.lib.delete(&map) {
                    Ok(()) => {
                        desk.studio.pictures.remove(&format!("map:{map}"));
                        desk.tell("Deleted");
                    }
                    Err(e) => desk.complain(&e),
                }
                desk.refresh_shelf();
            }
        }
        Dialog::Share { name, code } => {
            let r = window(pen, 1000.0, 520.0, "SHARE");
            let text = format!(
                "Send this to a friend. They choose PASTE A CODE in their workshop, and get \"{name}\"."
            );
            say(pen, r, 90.0, &text);
            let page = rect(r.position.x + 40.0, r.position.y + 146.0, r.size.x - 80.0, 216.0);
            pen.round(page, 16.0, rgb(INK));
            let style = body(18.0, rgb(LILAC)).left();
            let per = 84;
            for (i, line) in code.as_bytes().chunks(per).take(8).enumerate() {
                let mut line = String::from_utf8_lossy(line).to_string();
                if i == 7 && code.len() > per * 8 {
                    line += "…";
                }
                pen.text_fit(
                    &line,
                    page.position + v2(20.0, 24.0 + i as f32 * 24.0),
                    page.size.x - 40.0,
                    style,
                );
            }
            let y = r.position.y + 410.0;
            let x = r.position.x + 40.0;
            if desk.im.text_button(
                pen,
                id("again"),
                rect(x, y, 300.0, 68.0),
                PURPLE,
                true,
                "COPY AGAIN",
            ) {
                desk.copy_code();
            }
            if desk.im.text_button(
                pen,
                id("file"),
                rect(x + 310.0, y, 300.0, 68.0),
                BLUE,
                true,
                "SAVE AS A FILE",
            ) {
                desk.orders.push(Order::SaveFile { name: maps::slug(&name) });
            }
            if desk.im.text_button(
                pen,
                id("done"),
                rect(x + 620.0, y, 300.0, 68.0),
                PLAY,
                true,
                "DONE",
            ) {
                desk.dialog = None;
            }
        }
        Dialog::Import { error } => {
            let r = window(pen, 900.0, 430.0, "IMPORT A MAP");
            say(pen, r, 86.0, "Copy the code that you were sent, and paste it here.");
            let field = rect(r.position.x + 40.0, r.position.y + 136.0, 560.0, 62.0);
            let act = desk.im.act(id("field"), field);
            if desk.typing != Some(Typing::Code) {
                pen.round(field, 18.0, rgb(INK));
                pen.round_line(field, 18.0, 4.0, rgb(PANEL_HI));
                pen.text("TFM2-…", field.position + v2(24.0, 31.0), body(24.0, rgb(GREY)).left());
                if act.clicked {
                    desk.ask(Typing::Code, field, String::new(), 40_000, 22);
                }
            }
            if desk.im.text_button(
                pen,
                id("paste"),
                rect(r.position.x + 616.0, r.position.y + 136.0, 244.0, 62.0),
                PLAY,
                true,
                "PASTE",
            ) {
                desk.paste_code();
            }
            if let Some(e) = error {
                pen.paragraph(
                    &e,
                    r.position + v2(r.size.x / 2.0, 246.0),
                    r.size.x - 100.0,
                    body(22.0, rgb(0xff8a8a)),
                );
            } else {
                pen.text(
                    "You can also drop a file onto the window.",
                    r.position + v2(r.size.x / 2.0, 246.0),
                    body(20.0, rgb(LILAC)),
                );
            }
            let y = r.position.y + 318.0;
            if desk.im.text_button(
                pen,
                id("open"),
                rect(r.position.x + 40.0, y, 400.0, 68.0),
                BLUE,
                true,
                "OPEN A FILE",
            ) {
                desk.orders.push(Order::OpenFile);
            }
            if desk.im.text_button(
                pen,
                id("no"),
                rect(r.position.x + 460.0, y, 400.0, 68.0),
                PLUM,
                true,
                "NEVER MIND",
            ) {
                desk.dialog = None;
            }
        }
        Dialog::Recover { from, map } => {
            let r = window(pen, 800.0, 330.0, "WELCOME BACK");
            let text = format!(
                "Last time ended before you could save \"{}\". It is still here. Go on with it?",
                map.name
            );
            say(pen, r, 118.0, &text);
            let y = r.position.y + 216.0;
            if desk.im.text_button(
                pen,
                id("no"),
                rect(r.position.x + 40.0, y, 350.0, 72.0),
                RED,
                true,
                "THROW AWAY",
            ) {
                desk.lib.clear_autosave();
                desk.dialog = None;
            }
            if desk.im.text_button(
                pen,
                id("yes"),
                rect(r.position.x + 410.0, y, 350.0, 72.0),
                PLAY,
                true,
                "GO ON",
            ) {
                let old = from.as_ref().and_then(|id| desk.lib.open(id).ok());
                desk.recover(from, *map, old);
            }
        }
        Dialog::Bots => {
            let r = window(pen, 760.0, 400.0, "TEST WITH");
            pen.text("Bots", r.position + v2(50.0, 88.0), body(24.0, rgb(LILAC)).left());
            let names = ["None", "1", "2", "3", "4", "5", "6", "7"];
            let row = rect(r.position.x + 40.0, r.position.y + 110.0, 680.0, 48.0);
            if let Some(i) =
                desk.im.choice(pen, id("bot count"), row, &names, Some(desk.bots as usize))
            {
                desk.bots = i as u8;
            }
            pen.text(
                "How good they are",
                r.position + v2(50.0, 190.0),
                body(24.0, rgb(LILAC)).left(),
            );
            let names: Vec<String> = BotLevel::ALL.iter().map(|l| format!("{l:?}")).collect();
            let names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
            let row = rect(r.position.x + 40.0, r.position.y + 212.0, 680.0, 48.0);
            let now = BotLevel::ALL.iter().position(|l| *l == desk.level);
            if let Some(i) = desk.im.choice(pen, id("bot level"), row, &names, now) {
                desk.level = BotLevel::ALL[i];
            }
            let y = r.position.y + 294.0;
            if desk.im.text_button(
                pen,
                id("ok"),
                rect(r.position.x + 40.0, y, 330.0, 68.0),
                PLUM,
                true,
                "OK",
            ) {
                desk.dialog = None;
            }
            if desk.im.text_button(
                pen,
                id("go"),
                rect(r.position.x + 390.0, y, 330.0, 68.0),
                PLAY,
                true,
                "TEST NOW",
            ) {
                desk.dialog = None;
                desk.test();
            }
        }
    }
}

impl Desk {
    /// Goes on with what was autosaved. `old`: the map in the library that it is a version of.
    pub fn recover(&mut self, from: Option<String>, map: MapDef, old: Option<MapDef>) {
        let from = from.filter(|_| old.is_some());
        self.edit(map, from);
        self.set_saved(old.unwrap_or_default());
    }
}

/// News at the bottom of the screen.
pub fn toast(desk: &mut Desk, pen: &mut Pen) {
    let Some((text, bad, age)) = desk.toast.clone() else { return };
    let style = display(23.0, rgb(CREAM));
    let lines = pen.wrap(&text, 900.0, style);
    let w = lines.iter().map(|l| pen.width(l, style)).fold(0.0, f32::max) + 80.0;
    let h = 28.0 + lines.len() as f32 * 30.0;
    let last = if bad { 6.0 } else { 3.0 };
    let up = back_out(age * 5.0) * 1.0;
    let r = rect((W - w) / 2.0 - 20.0, H - 70.0 - h * up, w, h);
    pen.faded(((last - age) * 3.0).min(age * 8.0), |pen| {
        let color = if bad { RED } else { PLAY };
        pen.round(Rect2::new(r.position + v2(0.0, 6.0), r.size), 20.0, rgb(color).darkened(0.45));
        pen.round(r, 20.0, rgb(color));
        for (i, line) in lines.iter().enumerate() {
            pen.text(line, r.position + v2(w / 2.0, 29.0 + i as f32 * 30.0), style);
        }
    });
}
