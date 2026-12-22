//! The book of everything: cards, maps, what there is on them, and rules. Lists come from the
//! core's tables; nothing here knows how many of anything there are.

use super::cards;
use super::extra::Extra;
use super::grid::{Grid, Look, Spec};
use super::icons::{glyph, glyph_for};
use super::kit::*;
use super::pages::{PageNode, page, window};
use super::rules::{TWISTS, mode_about, mode_icon, mode_name};
use super::studio::{Album, Screen, Show};
use super::tabs::{cycle, tabs};
use super::{Action, Ctx, Shared};
use crate::catalog::{self, Change, Filter, Kind, Sort};
use crate::guide::{self, ENTRIES};
use godot::classes::Control;
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use tumblefire_core::cards::{CARDS, CardId, Rarity};
use tumblefire_core::maps;
use tumblefire_core::protocol::{MapDef, Mode};

const TITLES: [&str; 4] = ["CARDS", "MAPS", "ELEMENTS", "RULES"];
const RARITIES: [Rarity; 3] = [Rarity::Common, Rarity::Uncommon, Rarity::Rare];
/// Everything below the tabs.
const BODY: Rect2 = rect(110.0, 236.0, 1700.0, 740.0);

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    window(ctx, &root, rect(80.0, 96.0, 1760.0, 906.0), "CODEX");
    let which: fn(&mut Extra) -> &mut usize = |e| &mut e.codex;
    let bar = tabs(ctx, &root, rect(110.0, 160.0, 1420.0, 56.0), &TITLES, which);
    let c = ctx.clone();
    button(ctx, &root, rect(1560.0, 158.0, 250.0, 58.0), "DONE", GO, move || c.act(Action::Back));

    let layers: Vec<(Gd<Control>, Grid)> = [cards_tab, maps_tab, elements_tab, rules_tab]
        .map(|f| {
            let layer = layer(&root);
            let grid = f(ctx, &layer);
            (layer, grid)
        })
        .into();
    let c = ctx.clone();
    let mut shown = usize::MAX;
    sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        let tab = c.shared.borrow().extra.codex.min(TITLES.len() - 1);
        if tab == shown {
            return;
        }
        // Whoever was in one of the lists gets to the next one.
        let inside = layers.iter().any(|l| l.1.node.has_focus());
        for (i, (layer, _)) in layers.iter().enumerate() {
            layer.clone().set_visible(i == tab);
        }
        if inside || shown == usize::MAX {
            layers[tab].1.node.clone().grab_focus();
        }
        shown = tab;
    });
    PageNode::new(root, &bar.buttons[0])
}

// ---------------------------------------------------------------- cards

/// The current selection of cards, only worked out anew when something about it changes.
#[derive(Default)]
struct List {
    filter: Filter,
    key: Option<(Filter, bool, usize, usize)>,
    ids: Vec<CardId>,
}

fn visible(s: &Shared, id: CardId) -> bool {
    s.settings.reveal_cards || catalog::known(s.record(), id)
}

impl List {
    fn update(&mut self, s: &Shared) {
        let key =
            (self.filter.clone(), s.settings.reveal_cards, s.selected, s.record().cards.len());
        if self.key.as_ref() != Some(&key) {
            self.ids = self.filter.apply(s.record(), |id| visible(s, id));
            self.key = Some(key);
        }
    }
}

/// The next of some choices, with "all of them" between the last and the first.
fn after<T: Copy + PartialEq>(all: &[T], now: Option<T>) -> Option<T> {
    let i = now.and_then(|n| all.iter().position(|a| *a == n)).map_or(0, |i| i + 1);
    all.get(i).copied()
}

fn cards_tab(ctx: &Ctx, root: &Gd<Control>) -> Grid {
    let list = Rc::new(RefCell::new(List::default()));
    let (x, y) = (BODY.position.x, BODY.position.y);

    let mut search = line_edit(root, rect(x, y, 290.0, 60.0), "", 24, 26);
    search.set_placeholder("Search");
    let l = list.clone();
    search.signals().text_changed().connect(move |text: GString| {
        l.borrow_mut().filter.text = text.to_string();
    });
    let mut me = search.clone();
    search.signals().text_submitted().connect(move |_: GString| me.release_focus());

    let (a, b) = (list.clone(), list.clone());
    let value = move |_: &Shared| {
        a.borrow().filter.rarity.map_or("ALL".into(), |r| cards::rarity(r).0.to_string())
    };
    cycle(ctx, root, rect(x + 306.0, y, 196.0, 60.0), "Rarity", value, move || {
        let f = &mut b.borrow_mut().filter;
        f.rarity = after(&RARITIES, f.rarity);
    });
    let (a, b) = (list.clone(), list.clone());
    let value = move |_: &Shared| a.borrow().filter.kind.map_or("ANYTHING", Kind::name).to_string();
    cycle(ctx, root, rect(x + 518.0, y, 196.0, 60.0), "Changes", value, move || {
        let f = &mut b.borrow_mut().filter;
        f.kind = after(&Kind::ALL, f.kind);
    });
    let (a, b) = (list.clone(), list.clone());
    let value = move |_: &Shared| a.borrow().filter.sort.name().to_string();
    cycle(ctx, root, rect(x + 730.0, y, 196.0, 60.0), "Sorted by", value, move || {
        let f = &mut b.borrow_mut().filter;
        f.sort = after(&Sort::ALL, Some(f.sort)).unwrap_or_default();
    });
    let c = ctx.clone();
    let value = |s: &Shared| if s.settings.reveal_cards { "SHOWN" } else { "HIDDEN" }.to_string();
    cycle(ctx, root, rect(x + 942.0, y, 164.0, 60.0), "Not seen yet", value, move || {
        let on = &mut c.shared.borrow_mut().settings.reveal_cards;
        *on = !*on;
        c.act(Action::SettingsChanged);
    });

    let (c, l) = (ctx.clone(), list.clone());
    let count = move || {
        let mut l = l.borrow_mut();
        l.update(&c.shared.borrow());
        l.ids.len()
    };
    let (c, l) = (ctx.clone(), list.clone());
    let cell = move |pen: &mut Pen, i: usize, size: V2, look: Look| {
        let s = c.shared.borrow();
        let Some(&id) = l.borrow().ids.get(i) else { return };
        card_cell(pen, &s, id, size, look);
    };
    let spec = Spec { columns: 7, height: 148.0, gap: 12.0 };
    let area = rect(x - 10.0, y + 74.0, 1136.0, 666.0);
    let grid = Grid::new(ctx, root, area, spec, count, |_| {}, cell);

    let (c, l, g) = (ctx.clone(), list, grid.clone());
    let mut details: Option<(CardId, Vec<Change>)> = None;
    let mut filter = Filter::default();
    let side = rect(1246.0, y, 564.0, 740.0);
    sketch(ctx, root, side, move |pen| {
        let s = c.shared.borrow();
        let l = l.borrow();
        if l.filter != filter {
            filter = l.filter.clone();
            g.rewind();
        }
        let size = side.size;
        pen.well(Rect2::new(V2::ZERO, size));
        let Some(&id) = l.ids.get(g.current()) else {
            let text = "Another word, or fewer filters, may find it.";
            let size = size / 2.0;
            pen.notice(size, v2(460.0, 330.0), "eye", "No such card", text, rgb(ORANGE));
            return;
        };
        if details.as_ref().is_none_or(|d| d.0 != id) {
            let changes = tumblefire_core::cards::get(id).map(catalog::changes);
            details = Some((id, changes.unwrap_or_default()));
        }
        let changes = &details.as_ref().expect("just filled").1;
        card_details(pen, &s, id, changes, size);
    });
    grid
}

fn card_cell(pen: &mut Pen, s: &Shared, id: CardId, size: V2, look: Look) {
    let all = Rect2::new(V2::ZERO, size);
    let Some(def) = tumblefire_core::cards::get(id) else { return };
    let color = cards::rarity(def.rarity).1;
    let hot = look.hot || (look.selected && nav());
    let mid = size.x / 2.0;
    if !visible(s, id) {
        // The bill has been torn off; only its print is left on the wall.
        pen.round(all.grow(-3.0), 0.0, rgb(if hot { PANEL_HI } else { NIGHT }));
        let ink = rgb(if hot { QUIET } else { GREY });
        glyph(pen, glyph_for(def.icon, def.name), v2(mid, 56.0), 27.0, ink, rgb(NIGHT));
        pen.text("?", v2(mid, 118.0), stencil(34.0, ink));
        return;
    }
    let hold = Hold { hot, ..Default::default() };
    let by = pen.bill(rect(3.0, 3.0, size.x - 8.0, size.y - 10.0), color, hold);
    pen.fill(rect(12.0 + by.x, 12.0 + by.y, 18.0, 10.0), rgb(INK));
    pen.fill(rect(14.0 + by.x, 14.0 + by.y, 14.0, 6.0), color);
    let mid = mid + by.x;
    cards::chip(pen, id, v2(mid, 54.0 + by.y), 72.0, 1);
    let style = stencil(20.0, rgb(INK));
    let lines = pen.wrap(&def.name.to_uppercase(), size.x - 20.0, style);
    for (i, line) in lines.iter().take(2).enumerate() {
        let y = 116.0 + by.y + (i as f32 - (lines.len().min(2) - 1) as f32 / 2.0) * 20.0;
        pen.text_fit(line, v2(mid, y), size.x - 20.0, style);
    }
    let picked = s.record().card(id).picked;
    if picked > 0 {
        let r = rect(size.x - 42.0 + by.x, 9.0 + by.y, 32.0, 24.0);
        pen.fill(r, rgb(INK));
        let style = stencil(19.0, rgb(YELLOW));
        pen.text_fit(&picked.to_string(), r.center(), 28.0, style);
    }
}

fn card_details(pen: &mut Pen, s: &Shared, id: CardId, changes: &[Change], size: V2) {
    let Some(def) = tumblefire_core::cards::get(id) else { return };
    let known = visible(s, id);
    let mid = v2(154.0, 210.0);
    let k = 0.74;
    pen.at(mid, -0.015, v2(k, k), |pen| {
        if known {
            cards::front(pen, id, 0.0, 0);
        } else {
            cards::back(pen);
        }
    });
    // What there is to say about it and oneself.
    let x = 320.0;
    let stat = s.record().card(id);
    let numbers = [
        ("OFFERED", stat.seen, BLUE),
        ("PICKED", stat.picked, YELLOW),
        ("ROUNDS WON", stat.won, GREEN),
    ];
    for (i, (label, n, color)) in numbers.into_iter().enumerate() {
        let r = rect(x, 28.0 + i as f32 * 88.0, size.x - x - 24.0, 76.0);
        pen.slip(r);
        pen.fill(rect(r.position.x + 8.0, r.position.y + 10.0, 7.0, 56.0), rgb(color));
        let ink = rgb(INK);
        pen.text(&n.to_string(), r.position + v2(26.0, 28.0), stencil(41.0, ink).left());
        pen.text(label, r.position + v2(26.0, 58.0), body(20.0, ink).left());
    }
    if !known {
        let text =
            "You have not been offered this one yet. Once you have, everything about it is here.";
        pen.paragraph(text, v2(size.x / 2.0, 520.0), 440.0, body(28.0, rgb(PAPER)));
        return;
    }
    let y = 300.0;
    let times = if def.max_stacks == 1 {
        "Only one per person".to_string()
    } else {
        format!("Stacks up to {} times", def.max_stacks)
    };
    pen.paragraph(
        &times,
        v2(x + (size.x - x - 24.0) / 2.0, y + 10.0),
        210.0,
        body(24.0, rgb(PAPER)),
    );
    let kinds = catalog::kinds(def).iter().map(|k| k.name()).collect::<Vec<_>>().join(", ");
    let style = body(20.0, rgb(QUIET));
    pen.paragraph(&kinds, v2(x + (size.x - x - 24.0) / 2.0, y + 66.0), 210.0, style);

    let top = 424.0;
    let stacks = def.max_stacks > 1;
    let columns: [f32; 3] = [312.0, 424.0, 536.0];
    let head = body(20.0, rgb(PAPER_EDGE)).right();
    pen.text("WITHOUT", v2(columns[0], top), head);
    pen.text("WITH IT", v2(columns[1], top), head);
    if stacks {
        pen.text(&format!("WITH {}", def.max_stacks), v2(columns[2], top), head);
    }
    let step = ((size.y - top - 36.0) / changes.len().max(1) as f32).min(36.0);
    let font = (step * 0.68).min(23.0);
    for (i, c) in changes.iter().enumerate() {
        let y = top + 20.0 + step * (i as f32 + 0.5);
        if i % 2 == 0 {
            pen.fill(rect(16.0, y - step / 2.0, size.x - 32.0, step), rgb(PANEL));
        }
        pen.text_fit(c.one.label, v2(28.0, y), 180.0, body(font, rgb(PAPER)).left());
        let style = display(font, rgb(QUIET)).right();
        pen.text(&c.before.text(), v2(columns[0], y), style);
        let shades = [Some(&c.one), stacks.then_some(&c.max)];
        for (fact, x) in shades.into_iter().zip(&columns[1..]) {
            let Some(fact) = fact else { continue };
            let color = match fact.better_than(&c.before) {
                Some(true) => GOOD,
                Some(false) => BAD,
                None => PAPER,
            };
            pen.text(&fact.text(), v2(*x, y), Text { color: rgb(color), ..style });
        }
    }
}

// ---------------------------------------------------------------- maps

fn maps_tab(ctx: &Ctx, root: &Gd<Control>) -> Grid {
    let all: Rc<Vec<MapDef>> = Rc::new(maps::all());
    let album = Rc::new(RefCell::new(Album::new(root)));
    let (x, y) = (BODY.position.x, BODY.position.y);
    let m = all.clone();
    let (c, maps, pictures) = (ctx.clone(), all.clone(), album.clone());
    let cell = move |pen: &mut Pen, i: usize, size: V2, look: Look| {
        let map = &maps[i];
        let hot = look.hot || (look.selected && nav());
        let r = Rect2::new(V2::ZERO, size);
        let r = rect(2.0, 2.0, r.size.x - 6.0, r.size.y - 8.0);
        let hold = Hold { lit: look.selected, hot, ..Default::default() };
        let by = pen.bill(r, rgb(QUIET), hold);
        let picture = rect(10.0 + by.x, 10.0 + by.y, size.x - 22.0, size.y - 58.0);
        match pictures.borrow().get(&map.name) {
            Some(texture) => pen.texture(texture, picture),
            None => pen.fill(picture, rgb(INK)),
        }
        let name = map.name.to_uppercase();
        let s = c.shared.borrow();
        let tally = s.record().maps.get(&maps::slug(&map.name)).copied().unwrap_or_default();
        // Next to the trophy, if there is one.
        let room = size.x - if tally.won > 0 { 62.0 } else { 24.0 };
        let at = v2(8.0 + room / 2.0, size.y - 27.0) + by;
        pen.text_fit(&name, at, room - 12.0, stencil(25.0, rgb(INK)));
        if tally.won > 0 {
            pen.stamp("trophy", v2(size.x - 26.0, size.y - 28.0) + by, 13.0, rgb(YELLOW), rgb(INK));
        }
    };
    let spec = Spec { columns: 4, height: 188.0, gap: 14.0 };
    let area = rect(x - 10.0, y - 10.0, 1090.0, 750.0);
    let grid = Grid::new(ctx, root, area, spec, move || m.len(), |_| {}, cell);

    let side = rect(1200.0, y, 610.0, 740.0);
    let screen = RefCell::new(Screen::new(root, (960, 540)));
    let (c, g) = (ctx.clone(), grid.clone());
    sketch(ctx, root, side, move |pen| {
        album.borrow_mut().work(&all);
        let s = c.shared.borrow();
        let size = side.size;
        pen.well(Rect2::new(V2::ZERO, size));
        let Some(map) = all.get(g.current()) else { return };
        let mut screen = screen.borrow_mut();
        screen.play(&map.name, Show::Fight(map), s.mirror(), dt());
        let picture = rect(14.0, 14.0, size.x - 28.0, (size.x - 28.0) * 9.0 / 16.0);
        if let Some(texture) = screen.picture() {
            pen.texture(&texture, picture);
        }
        let top = picture.end().y;
        let name = map.name.to_uppercase();
        pen.text_fit(&name, v2(26.0, top + 44.0), 430.0, display(50.0, rgb(PAPER)).left());
        let theme = guide::theme_name(map.theme);
        pen.text(theme, v2(size.x - 30.0, top + 44.0), body(26.0, rgb(PAPER_EDGE)).right());
        let tally = s.record().maps.get(&maps::slug(&map.name)).copied().unwrap_or_default();
        let line = match tally.played {
            0 => "You have not played here yet.".to_string(),
            1 => format!("1 round played, {} won", tally.won),
            n => format!("{n} rounds played, {} won", tally.won),
        };
        pen.text(&line, v2(28.0, top + 88.0), body(25.0, rgb(YELLOW)).left());
        // What to look out for.
        let mut at = v2(26.0, top + 118.0);
        for entry in guide::found_on(map) {
            let style = body(23.0, rgb(INK)).left();
            let w = pen.width(entry.name, style) + 56.0;
            if at.x + w > size.x - 24.0 {
                at = v2(26.0, at.y + 50.0);
            }
            if at.y + 42.0 > size.y {
                break;
            }
            pen.fill(Rect2::new(at + v2(3.0, 4.0), v2(w, 40.0)), rgb(INK));
            pen.fill(Rect2::new(at, v2(w, 40.0)), rgb(PAPER_EDGE));
            pen.stamp(entry.icon, at + v2(21.0, 20.0), 15.0, rgb(YELLOW), rgb(INK));
            pen.text(entry.name, at + v2(44.0, 20.0), style);
            at.x += w + 10.0;
        }
    });
    grid
}

// ---------------------------------------------------------------- elements

/// A line of a list to choose from, on paper.
fn entry_row(pen: &mut Pen, size: V2, hot: bool, chosen: bool) -> V2 {
    let hold = Hold { lit: chosen, hot, ..Default::default() };
    pen.bill(rect(2.0, 2.0, size.x - 6.0, size.y - 8.0), rgb(QUIET), hold)
}

fn elements_tab(ctx: &Ctx, root: &Gd<Control>) -> Grid {
    let (x, y) = (BODY.position.x, BODY.position.y);
    let cell = |pen: &mut Pen, i: usize, size: V2, look: Look| {
        let e = &ENTRIES[i];
        let hot = look.hot || (look.selected && nav());
        let by = entry_row(pen, size, hot, look.selected);
        let mid = size.y / 2.0 - 2.0;
        let front = rgb(if look.selected { YELLOW } else { PAPER });
        pen.stamp(e.icon, v2(44.0, mid) + by, 24.0, front, rgb(INK));
        let style = stencil(27.0, rgb(INK)).left();
        pen.text_fit(&e.name.to_uppercase(), v2(84.0, mid) + by, size.x - 100.0, style);
    };
    let spec = Spec { columns: 2, height: 78.0, gap: 14.0 };
    let area = rect(x - 10.0, y - 10.0, 740.0, 750.0);
    let grid = Grid::new(ctx, root, area, spec, || ENTRIES.len(), |_| {}, cell);

    let side = rect(850.0, y, 960.0, 740.0);
    let screen = RefCell::new(Screen::new(root, (1280, 720)));
    let scenes: Vec<MapDef> = ENTRIES.iter().map(|e| (e.scene)()).collect();
    let on: Vec<String> = {
        let maps = maps::all();
        let names = |e: &guide::Entry| {
            let on: Vec<_> = maps.iter().filter(|m| (e.on)(m)).map(|m| m.name.as_str()).collect();
            if on.len() == maps.len() { "Everywhere".into() } else { on.join(", ") }
        };
        ENTRIES.iter().map(names).collect()
    };
    let (c, g) = (ctx.clone(), grid.clone());
    sketch(ctx, root, side, move |pen| {
        let s = c.shared.borrow();
        let size = side.size;
        pen.well(Rect2::new(V2::ZERO, size));
        let i = g.current().min(ENTRIES.len() - 1);
        let e = &ENTRIES[i];
        let mut screen = screen.borrow_mut();
        screen.play(e.name, Show::Scene(&scenes[i], e.act), s.mirror(), dt());
        let picture = rect(16.0, 16.0, size.x - 32.0, (size.x - 32.0) * 9.0 / 16.0);
        if let Some(texture) = screen.picture() {
            pen.texture(&texture, picture);
        }
        let top = picture.end().y;
        let name = e.name.to_uppercase();
        pen.text(&name, v2(30.0, top + 42.0), display(50.0, rgb(PAPER)).left());
        pen.text_fit(e.text, v2(34.0, top + 94.0), size.x - 68.0, body(28.0, rgb(PAPER)).left());
        let line = format!("On: {}", on[i]);
        let mut style = body(22.0, rgb(PAPER_EDGE)).left();
        let mut lines = pen.wrap(&line, size.x - 68.0, style);
        while lines.len() > 2 && style.size > 14.0 {
            style.size -= 1.0;
            lines = pen.wrap(&line, size.x - 68.0, style);
        }
        for (j, line) in lines.iter().enumerate() {
            pen.text(line, v2(34.0, top + 134.0 + j as f32 * style.size * 1.25), style);
        }
    });
    grid
}

// ---------------------------------------------------------------- modes and mutators

fn rules_tab(ctx: &Ctx, root: &Gd<Control>) -> Grid {
    let modes = Mode::ALL.len();
    let c = ctx.clone();
    let cell = move |pen: &mut Pen, i: usize, size: V2, look: Look| {
        let s = c.shared.borrow();
        let hot = look.hot || (look.selected && nav());
        let mode = Mode::ALL.get(i).copied();
        let (icon, name, about) = match mode {
            Some(m) => (mode_icon(m), mode_name(m), mode_about(m)),
            None => {
                let t = &TWISTS[i - modes];
                (t.icon, t.name, t.about)
            }
        };
        let color = rgb(if mode.is_some() { ORANGE } else { VIOLET });
        let hold = Hold { hot, ..Default::default() };
        let by = pen.bill(rect(2.0, 2.0, size.x - 6.0, size.y - 8.0), color, hold);
        let ink = rgb(INK);
        pen.stamp(icon, v2(66.0, size.y / 2.0 - 2.0) + by, 40.0, rgb(PAPER_WHITE), color);
        let kind = if mode.is_some() { "MODE" } else { "MUTATOR" };
        pen.text(kind, v2(size.x - 24.0, 24.0) + by, body(19.0, ink).right());
        let title = name.to_uppercase();
        pen.text_fit(&title, v2(124.0, 40.0) + by, 300.0, stencil(33.0, ink).left());
        let style = body(23.0, ink).left();
        for (j, line) in pen.wrap(about, size.x - 150.0, style).iter().take(3).enumerate() {
            pen.text(line, v2(124.0, 75.0 + j as f32 * 26.0) + by, style);
        }
        if let Some(mode) = mode {
            let key = crate::progress::mode_key(mode);
            let t = s.record().modes.get(&key).copied().unwrap_or_default();
            if t.played > 0 {
                let text = format!("{} of {} won", t.won, t.played);
                let style = body(20.0, rgb(GOOD_ON_PAPER)).right();
                pen.text(&text, v2(size.x - 24.0, 46.0) + by, style);
            }
        }
    };
    let spec = Spec { columns: 3, height: 150.0, gap: 18.0 };
    let area = rect(BODY.position.x - 10.0, BODY.position.y, 1734.0, 660.0);
    let count = move || modes + TWISTS.len();
    let grid = Grid::new(ctx, root, area, spec, count, |_| {}, cell);
    let line = format!(
        "{} cards, {} maps and {modes} modes; mutators can be combined. {}",
        CARDS.len(),
        maps::all().len(),
        "Set them up in a room of your own."
    );
    let at = rect(W / 2.0, BODY.end().y - 34.0, 1.0, 1.0);
    sketch(ctx, root, at, move |pen| pen.text(&line, V2::ZERO, body(25.0, rgb(PAPER_EDGE))));
    grid
}
