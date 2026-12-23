//! The panels around the map: tools on the left, properties and checks on the right, everything
//! else at the top.

use super::desk::{Desk, Dialog, LEFT, RIGHT, TOP, Typing, shortcut};
use super::fields::{self, Id, Kind, Value};
use super::im::{Im, Number, id, plain};
use super::model::Item;
use super::palette::{self, GROUPS, Make};
use super::signs::sign;
use super::studio::Studio;
use super::tools::{Link, Tool};
use crate::style::paper::shifted;
use crate::ui::kit::*;
use godot::prelude::*;
use tumblefire_core::protocol::*;

const PLAY: u32 = GO;
const PLUM: u32 = PLAIN;

pub fn draw(desk: &mut Desk, pen: &mut Pen) {
    tools(desk, pen);
    properties(desk, pen);
    top(desk, pen);
    hint(desk, pen);
}

fn panel(pen: &mut Pen, im: &mut Im, r: Rect2) {
    im.block(r.grow(6.0));
    pen.board(r);
}

// ---------------------------------------------------------------- tools

/// Pictures show the thing itself, as it looks in this theme.
fn picture(pen: &mut Pen, studio: &mut Studio, make: Make, theme: Theme, r: Rect2) {
    let c = r.position + r.size / 2.0;
    match make {
        Make::Polygon => return sign(pen, "corner", c, 19.0, rgb(PAPER), rgb(PANEL_HI)),
        Make::Spawn => {
            let look = PlayerLook { color: 3, ..Default::default() };
            return crate::ui::blob::blob(pen, c, 17.0, look, Default::default());
        }
        _ => {}
    }
    let badge = match make {
        Make::Wind => Some(("wind", 15.0, v2(0.0, 0.0), PAPER)),
        Make::Gravity => Some(("gravity", 15.0, v2(0.0, 0.0), 0xc79bff)),
        Make::Water => Some(("drop", 12.0, v2(0.0, 0.0), 0x7fd4ff)),
        Make::Mover => Some(("travel", 12.0, v2(0.0, 13.0), YELLOW)),
        Make::Belt => Some(("forward", 8.0, v2(0.0, 13.0), YELLOW)),
        Make::Ledge => Some(("gravity", 8.0, v2(0.0, 13.0), YELLOW)),
        _ => None,
    };
    let key = format!("{make:?} {theme:?}");
    studio.icon(&key, || {
        let mut map = MapDef { theme, half_size: palette::blank().half_size, ..Default::default() };
        let wide = tumblefire_core::Vec2 { x: 2.0, y: 0.0 };
        // Long things are hard to make out in a small picture.
        let long = matches!(
            make,
            Make::Block | Make::Ledge | Make::Mover | Make::Belt | Make::Crumbler | Make::IceBlock
        );
        let mut part = if long {
            let tall =
                tumblefire_core::Vec2 { x: 0.0, y: if make == Make::Block { 1.0 } else { 0.0 } };
            make.draft(&map, wide * -0.55, wide * 0.55 + tall, true)
        } else {
            make.draft(&map, wide * 0.0, wide * 0.0, false)
        };
        for s in &mut part.statics {
            s.motion = None;
        }
        for j in &mut part.joints {
            // Short ropes will do.
            if let JointKind::Rope { length } = &mut j.kind {
                j.anchor_a.y = -2.2;
                *length = 2.2;
            }
        }
        part.beams.iter_mut().for_each(|b| b.off = 0.0);
        if make == Make::Button {
            let s = &mut part.statics[0];
            s.pos = part.plates[0].pos - tumblefire_core::Vec2 { x: 0.0, y: 1.0 };
            s.shape = Shape::rect(1.5, 0.4);
        }
        if make == Make::Portals {
            for (e, x) in part.portals[0].ends.iter_mut().zip([-1.0, 1.0]) {
                e.pos.x = x;
            }
        }
        map.name = "icon".into();
        MapDef { name: map.name, ..part }
    });
    if let Some(t) = studio.pictures.get(&key) {
        // Never much higher than the space above the caption.
        let w = r.size.x.min(r.size.y * 1.36);
        let size = v2(w, w * 120.0 / 144.0);
        pen.image(t, Rect2::new(c - size / 2.0, size));
    }
    if let Some((name, s, at, color)) = badge {
        sign(pen, name, c + at, s, rgb(color), rgb(INK));
    }
}

fn tools(desk: &mut Desk, pen: &mut Pen) {
    let r = LEFT;
    panel(pen, &mut desk.im, r);
    let theme = desk.ed.map().theme;
    let (x0, mut y) = (r.position.x + 14.0, r.position.y + 14.0);
    let mut wanted = None;

    // Select, and the three that work on what is there.
    let w = (r.size.x - 28.0 - 3.0 * 8.0) / 4.0;
    let selects = [(
        Tool::Select,
        "pointer",
        "Select",
        "Click things, or draw a box around them. Drag to move them.",
    )];
    for (i, (tool, icon, name, text)) in selects.into_iter().enumerate() {
        let cell = rect(x0 + (w + 8.0) * i as f32, y, w * 2.0 + 8.0, 50.0);
        let on = desk.ed.tool == tool;
        let color = if on { ORANGE } else { PLUM };
        let me = id(("select", i));
        if desk.im.plate(pen, me, cell, color, true, on, |pen, c| {
            sign(pen, icon, c - v2(44.0, 0.0), 13.0, rgb(PAPER), rgb(color));
            pen.text("SELECT", c - v2(22.0, 0.0), label_style(22.0).left());
        }) {
            wanted = Some(tool);
        }
        desk.im.explain(me, cell, name, text, "V");
    }
    let cell = rect(x0 + (w + 8.0) * 2.0, y, w * 2.0 + 8.0, 50.0);
    let on = desk.ed.tool == Tool::Make(Make::Spawn);
    let me = id("spawn");
    if desk.im.plate(pen, me, cell, if on { ORANGE } else { PLUM }, true, on, |pen, c| {
        let look = PlayerLook { color: 3, ..Default::default() };
        crate::ui::blob::blob(pen, c - v2(44.0, 0.0), 14.0, look, Default::default());
        pen.text("SPAWN", c - v2(20.0, 0.0), label_style(22.0).left());
    }) {
        wanted = Some(Tool::Make(Make::Spawn));
    }
    let info = Make::Spawn.info();
    desk.im.explain(me, cell, info.name, info.blurb, "Y");
    y += 66.0;

    // As tall as fits, however many there are.
    let links = |title: &str| match title {
        "CONTRAPTIONS" => &Link::JOINTS[..],
        "TROUBLE" => &[Link::Wire],
        _ => &[],
    };
    let rows: usize = GROUPS.iter().map(|(t, m)| (m.len() + links(t).len()).div_ceil(4)).sum();
    let free = r.position.y + r.size.y - 12.0 - y - GROUPS.len() as f32 * 32.0;
    let h = (free / rows as f32 - 8.0).clamp(40.0, 68.0);
    let caption = if h > 54.0 { 19.0 } else { 0.0 };
    for (g, (title, makes)) in GROUPS.iter().enumerate() {
        pen.text(title, v2(x0 + 2.0, y + 9.0), stencil(20.0, rgb(PAPER)).left());
        let from = x0 + 12.0 + pen.width(title, stencil(20.0, rgb(PAPER)));
        let end = r.end().x - 44.0;
        pen.fill(rect(from, y + 9.0, (end - from).max(0.0), 2.0), rgb(GREY));
        let number = (g + 1).to_string();
        pen.cap(rect(r.end().x - 37.0, y - 1.0, 22.0, 21.0), &number, 17.0);
        y += 26.0;
        let all: Vec<Tool> = makes
            .iter()
            .map(|m| Tool::Make(*m))
            .chain(links(title).iter().map(|l| Tool::Link(*l)))
            .collect();
        for (i, &tool) in all.iter().enumerate() {
            let cell = rect(x0 + (i % 4) as f32 * (w + 8.0), y + (i / 4) as f32 * (h + 8.0), w, h);
            let me = id(("tool", g, i));
            let act = desk.im.act(me, cell);
            let on = desk.ed.tool == tool;
            let base = if on { rgb(YELLOW) } else { rgb(DIM) };
            let hold = Hold { lit: on, hot: act.hot, pressed: act.held, off: false };
            let (ink, lift) = pen.slab(cell, hold);
            let face = Rect2::new(cell.position + lift, cell.size - v2(3.0, 4.0));
            let photo = Rect2::new(face.position, face.size - v2(0.0, caption));
            let label = match tool {
                Tool::Make(make) => make.caption(),
                Tool::Link(link) => link.info().name,
                Tool::Select => "",
            };
            let info = match tool {
                Tool::Make(make) => {
                    picture(pen, &mut desk.studio, make, theme, photo);
                    make.info()
                }
                Tool::Link(link) => {
                    sign(
                        pen,
                        link.sign(),
                        photo.position + photo.size / 2.0,
                        15.0,
                        rgb(if on { INK } else { YELLOW }),
                        base,
                    );
                    link.info()
                }
                Tool::Select => continue,
            };
            if caption > 0.0 {
                let at = v2(face.center().x, face.end().y - 10.0);
                pen.fill(rect(face.position.x + 2.0, at.y - 9.0, w - 7.0, 17.0), base);
                pen.text_fit(label, at, w - 9.0, body(17.0, ink));
            }
            if act.clicked {
                wanted = Some(tool);
            }
            let key = shortcut(tool).unwrap_or_default();
            desk.im.explain(me, cell, info.name, info.blurb, &key);
        }
        y += all.len().div_ceil(4) as f32 * (h + 8.0) + 6.0;
    }
    if let Some(tool) = wanted {
        // Again: put it back.
        desk.take(if desk.ed.tool == tool { Tool::Select } else { tool });
    }
}

// ---------------------------------------------------------------- top

fn top(desk: &mut Desk, pen: &mut Pen) {
    let bar = rect(0.0, 0.0, W, TOP);
    desk.im.block(bar);
    pen.header(TOP);
    let (y, h) = (13.0, 52.0);

    let me = id("close");
    if desk.im.plate(pen, me, rect(16.0, y, 60.0, h), PLUM, true, false, |pen, c| {
        sign(pen, "back", c, 15.0, rgb(PAPER), rgb(PLUM))
    }) {
        desk.close();
    }
    desk.im.explain(me, rect(16.0, y, 60.0, h), "Your maps", "Back to the library.", "Esc");

    // The name, to be clicked.
    let plate = rect(92.0, y, 330.0, h);
    let me = id("name");
    let act = desk.im.act(me, plate);
    pen.round(plate, 0.0, rgb(INK));
    pen.round(plate.grow(-3.0), 0.0, rgb(if act.hot { PAPER_WHITE } else { PAPER_EDGE }));
    if desk.typing != Some(Typing::Name) {
        let name = desk.ed.map().name.clone();
        let (text, color) = if name.is_empty() {
            ("Name this map".to_string(), rgb(BAD_ON_PAPER))
        } else {
            (name.clone(), rgb(INK))
        };
        let c = plate.position + v2(18.0, h / 2.0);
        pen.text_fit(&text, c, 262.0, stencil(30.0, color).left());
        if desk.dirty() {
            pen.fill(rect(plate.position.x + 299.0, y + h / 2.0 - 7.0, 14.0, 14.0), rgb(INK));
            pen.fill(rect(plate.position.x + 302.0, y + h / 2.0 - 4.0, 8.0, 8.0), rgb(ORANGE));
        } else {
            sign(
                pen,
                "check",
                plate.position + v2(306.0, h / 2.0),
                9.0,
                rgb(GOOD_ON_PAPER),
                rgb(PAPER),
            );
        }
        if act.clicked {
            desk.ask(Typing::Name, plate, name, 32, 26);
        }
    }
    let text = if desk.dirty() {
        "Has changes that are not saved. Click to rename."
    } else {
        "Saved. Click to rename."
    };
    desk.im.explain(me, plate, "Name", text, "");

    let small = |i: f32, x: f32| rect(x + i * 62.0, y, 54.0, h);
    let mut x = 446.0;
    let quiet = PLAIN;
    for (i, name, title, key, able) in [
        (0.0, "undo", "Undo", "Ctrl Z", desk.ed.doc.can_undo()),
        (1.0, "redo", "Redo", "Ctrl Y", desk.ed.doc.can_redo()),
    ] {
        let r = small(i, x);
        let me = id(name);
        if desk.im.plate(pen, me, r, quiet, able, false, |pen, c| {
            sign(pen, name, c, 14.0, rgb(PAPER), rgb(quiet))
        }) {
            if name == "undo" {
                desk.ed.undo()
            } else {
                desk.ed.redo()
            };
        }
        desk.im.explain(me, r, title, "", key);
    }
    x += 140.0;

    // Grid: on or off, and how fine.
    let r = rect(x, y, 54.0, h);
    let on = desk.ed.snap;
    let color = if on { BLUE } else { quiet };
    let me = id("snap");
    if desk.im.plate(pen, me, r, color, true, on, |pen, c| {
        sign(pen, "grid", c, 14.0, rgb(PAPER), rgb(color))
    }) {
        desk.ed.snap = !on;
    }
    desk.im.explain(
        me,
        r,
        "Grid",
        "Things snap into place. Hold Alt to do the opposite for a moment.",
        "G",
    );
    let r = rect(x + 60.0, y, 104.0, h);
    pen.fill(r.grow(-3.0), rgb(PAPER_EDGE));
    pen.fill(r.grow(-5.0), rgb(INK));
    for (dir, name, at) in [(-1, "minus", 18.0), (1, "plus", 86.0)] {
        let cell = rect(r.position.x + at - 18.0, y, 36.0, h);
        let me = id(("step", name));
        let act = desk.im.act(me, cell);
        let c = cell.position + cell.size / 2.0;
        sign(pen, name, c, 6.0 + act.hover, mix(rgb(QUIET), rgb(YELLOW), act.hover), rgb(INK));
        if act.clicked {
            desk.coarser(dir);
        }
        let (title, key) = if dir < 0 { ("Finer grid", "[") } else { ("Coarser grid", "]") };
        desk.im.explain(me, cell, title, "", key);
    }
    let step = plain(desk.ed.step).trim_start_matches('0').to_string();
    pen.text(&step, r.position + r.size / 2.0, stencil(23.0, rgb(if on { PAPER } else { QUIET })));
    x += 178.0;

    let r = rect(x, y, 54.0, h);
    let on = desk.ed.mirror;
    let color = if on { BLUE } else { quiet };
    let me = id("mirror");
    if desk.im.plate(pen, me, r, color, true, on, |pen, c| {
        sign(pen, "mirror", c, 15.0, rgb(PAPER), rgb(color))
    }) {
        desk.ed.mirror = !on;
    }
    desk.im.explain(
        me,
        r,
        "Mirror mode",
        "Whatever you do on one side happens on the other side, too.",
        "M",
    );
    x += 78.0;

    let r = rect(x, y, 170.0, h);
    let on = desk.stage.running();
    let color = if on { ORANGE } else { quiet };
    let me = id("simulate");
    if desk.im.plate(pen, me, r, color, true, on, |pen, c| {
        let (icon, text) = if on { ("stop", "STOP") } else { ("gears", "SIMULATE") };
        let w = pen.width(text, label_style(22.0)) + 36.0;
        sign(pen, icon, c + v2(-w / 2.0 + 12.0, 0.0), 13.0, rgb(PAPER), rgb(color));
        pen.text(text, c + v2(-w / 2.0 + 36.0, 0.0), label_style(22.0).left());
    }) {
        desk.simulate();
    }
    desk.im.explain(
        me,
        r,
        "Simulate",
        "Lets things fall, swing and roll, to see what happens. Nothing gets lost.",
        "Space",
    );

    // On the right: share, save, and the way into the map.
    let playable = desk.report.playable();
    let mut right = W - 16.0;
    let r = rect(right - 190.0, y, 140.0, h);
    let me = id("test");
    let color = if playable { PLAY } else { GREY };
    if desk.im.plate(pen, me, r, color, true, false, |pen, c| {
        sign(pen, "play", c - v2(40.0, 0.0), 14.0, rgb(PAPER), rgb(color));
        pen.text("TEST", c - v2(18.0, 0.0), label_style(26.0).left());
    }) {
        desk.test();
    }
    let text = "Jump right in. Escape brings you back here.";
    desk.im.explain(me, r, "Test play", text, "T");
    let r = rect(right - 46.0, y, 46.0, h);
    let me = id("bots");
    let bots = desk.bots;
    if desk.im.plate(pen, me, r, color, true, false, |pen, c| {
        sign(pen, "person", c - v2(0.0, 9.0), 10.0, rgb(PAPER), rgb(color));
        pen.text(&bots.to_string(), c + v2(0.0, 14.0), label_style(19.0));
    }) {
        desk.dialog = Some(Dialog::Bots);
    }
    desk.im.explain(me, r, "Who to test with", "How many bots, and how good.", "");
    right -= 206.0;

    let r = rect(right - 116.0, y, 116.0, h);
    let me = id("save");
    if desk.im.plate(pen, me, r, BLUE, true, false, |pen, c| {
        sign(pen, "save", c - v2(32.0, 0.0), 13.0, rgb(PAPER), rgb(BLUE));
        pen.text(
            if playable { "SAVE" } else { "DRAFT" },
            c - v2(12.0, 0.0),
            label_style(23.0).left(),
        );
    }) {
        desk.save();
    }
    let (title, text) = if playable {
        ("Save", "Into your maps.")
    } else {
        ("Save as a draft", "It cannot be played yet, but you can go on later.")
    };
    desk.im.explain(me, r, title, text, "Ctrl S");
    right -= 124.0;
    let r = rect(right - 54.0, y, 54.0, h);
    let me = id("share");
    let color = if playable { VIOLET } else { GREY };
    if desk.im.plate(pen, me, r, color, true, false, |pen, c| {
        sign(pen, "share", c, 14.0, rgb(PAPER), rgb(color))
    }) {
        desk.share();
    }
    desk.im.explain(me, r, "Share", "Copies a code that others can paste into their game.", "");
}

// ---------------------------------------------------------------- properties

/// Two of these fit next to each other.
fn compact(id: Id) -> bool {
    use Id::*;
    matches!(
        id,
        X | Y
            | Width
            | Height
            | TravelX
            | TravelY
            | Period
            | Phase
            | LimitLow
            | LimitHigh
            | CrumbleDelay
            | CrumbleGone
            | WindSpeed
            | WindAngle
            | LaunchSpeed
            | LaunchAngle
            | Damage
            | Knockback
            | MotorSpeed
            | Torque
    )
}

fn properties(desk: &mut Desk, pen: &mut Pen) {
    let checks = 372.0;
    let r = rect(RIGHT.position.x, RIGHT.position.y, RIGHT.size.x, RIGHT.size.y - checks - 16.0);
    panel(pen, &mut desk.im, r);
    let title = fields::title(desk.ed.map(), &desk.ed.doc.sel);
    pen.text_fit(
        &title.to_uppercase(),
        r.position + v2(20.0, 28.0),
        190.0,
        stencil(27.0, rgb(PAPER)).left(),
    );
    if desk.ed.doc.sel.is_empty() {
        map_settings(desk, pen, r);
    } else {
        actions(desk, pen, r);
        sheet(desk, pen, r);
    }
    let y = r.position.y + r.size.y + 16.0;
    checks_card(desk, pen, rect(r.position.x, y, r.size.x, checks));
}

/// What can be done to the selection, as small buttons.
fn actions(desk: &mut Desk, pen: &mut Pen, r: Rect2) {
    let cut = desk.ed.can_cut();
    let list = [
        (
            "corner",
            "Edit corners",
            "Turns the box into a shape whose corners can be dragged.",
            "",
            cut,
        ),
        ("flip", "Flip", "Swaps left and right.", "F", true),
        ("copy", "Duplicate", "Ctrl and dragging does that, too.", "Ctrl D", true),
        ("bin", "Delete", "", "Del", true),
    ];
    let mut x = r.position.x + r.size.x - 14.0;
    for (icon, title, text, key, able) in list.into_iter().rev().filter(|l| l.4) {
        x -= 38.0;
        let cell = rect(x, r.position.y + 10.0, 36.0, 36.0);
        let me = id(("action", icon));
        let act = desk.im.act(me, cell);
        let danger = icon == "bin";
        let hot = rgb(if danger { RED } else { BLUE });
        let (ink, by) =
            pen.slab(cell, Hold { hot: act.hot, pressed: act.held, ..Default::default() });
        if act.hot {
            pen.fill(shifted(cell.grow(-4.0), by - v2(1.5, 2.0)), hot);
        }
        sign(pen, icon, cell.center() + by - v2(1.5, 2.0), 10.0, ink, rgb(DIM));
        desk.im.explain(me, cell, title, text, key);
        if act.clicked && able {
            match icon {
                "corner" => desk.ed.cut(),
                "flip" => desk.ed.flip(),
                "copy" => desk.ed.duplicate(),
                _ => desk.ed.delete(),
            }
        }
    }
}

/// Fields with their heights, two compact ones sharing a row.
fn sheet(desk: &mut Desk, pen: &mut Pen, r: Rect2) {
    let all = fields::fields(desk.ed.map(), &desk.ed.doc.sel);
    let mut rows: Vec<(f32, Vec<fields::Field>)> = vec![];
    for f in all.iter().cloned() {
        match (rows.last_mut(), compact(f.id)) {
            (Some((_, row)), true) if row.len() == 1 && compact(row[0].id) => row.push(f),
            _ => {
                let tall = matches!(f.kind, Kind::Choice(n) if n.len() > 3);
                let lines = if let Kind::Choice(n) = f.kind { n.len().div_ceil(4) } else { 1 };
                let h = if compact(f.id) {
                    64.0
                } else if tall {
                    30.0 + lines as f32 * 40.0
                } else {
                    44.0
                };
                rows.push((h, vec![f]));
            }
        }
    }
    if all.is_empty() && !desk.ed.doc.sel.iter().all(|i| matches!(i, Item::Spawn(_))) {
        let text = "Different kinds of things. You can still move, turn, copy, flip and delete them together.";
        let at = v2(r.position.x + r.size.x / 2.0, r.position.y + 110.0);
        pen.paragraph(text, at, r.size.x - 60.0, body(22.0, rgb(PAPER_EDGE)));
    }
    let links = attached(desk);
    let (top, bottom) = (r.position.y + 60.0, r.position.y + r.size.y - 12.0);
    let total: f32 =
        rows.iter().map(|r| r.0).sum::<f32>() + if links.is_empty() { 0.0 } else { 74.0 };
    let room = bottom - top;
    if r.contains_point(desk.im.mouse) {
        desk.fields_scroll += desk.im.wheel * 44.0;
    }
    desk.fields_scroll = desk.fields_scroll.clamp(0.0, (total - room).max(0.0));
    if total > room {
        let h = room * room / total;
        let y = top + (room - h) * desk.fields_scroll / (total - room);
        pen.fill(rect(r.position.x + r.size.x - 10.0, y, 6.0, h), rgb(PAPER_EDGE));
    }
    let mut y = top - desk.fields_scroll;
    for (h, row) in rows {
        if y >= top - 1.0 && y + h <= bottom + 1.0 {
            let x = r.position.x + 18.0;
            let w = r.size.x - 36.0;
            if compact(row[0].id) {
                for (i, f) in row.iter().enumerate() {
                    let half = (w - 12.0) / 2.0;
                    let cell = rect(x + i as f32 * (half + 12.0), y, half, h - 8.0);
                    pen.text(
                        f.label,
                        cell.position + v2(6.0, 9.0),
                        body(19.0, rgb(PAPER_EDGE)).left(),
                    );
                    field(desk, pen, f, rect(cell.position.x, y + 20.0, half, 36.0));
                }
            } else {
                let f = &row[0];
                match f.kind {
                    Kind::Choice(names) if names.len() > 3 => {
                        pen.text(
                            f.label,
                            v2(x + 6.0, y + 12.0),
                            body(21.0, rgb(PAPER_EDGE)).left(),
                        );
                        let per = 4;
                        for (k, chunk) in names.chunks(per).enumerate() {
                            let cell = rect(
                                x,
                                y + 26.0 + k as f32 * 40.0,
                                w * chunk.len() as f32 / per as f32,
                                36.0,
                            );
                            let now = match f.value {
                                Some(Value::Choice(i)) if i / per == k => Some(i % per),
                                _ => None,
                            };
                            if let Some(i) =
                                desk.im.choice(pen, id(("field", f.id, k)), cell, chunk, now)
                            {
                                desk.ed.set(f.id, Value::Choice(k * per + i));
                            }
                        }
                    }
                    _ => {
                        pen.text(f.label, v2(x + 6.0, y + 18.0), body(22.0, rgb(PAPER)).left());
                        let width = match f.kind {
                            Kind::Choice(n) => (n.len() as f32 * 76.0).min(230.0),
                            Kind::Switch => 66.0,
                            _ => 166.0,
                        };
                        field(desk, pen, f, rect(x + w - width, y, width, 36.0));
                    }
                }
            }
        }
        y += h;
    }
    if !links.is_empty() && y >= top - 1.0 && y + 74.0 <= bottom + 1.0 {
        pen.text("Held by", v2(r.position.x + 24.0, y + 12.0), body(19.0, rgb(PAPER_EDGE)).left());
        let mut x = r.position.x + 18.0;
        for item in links.into_iter().take(4) {
            let name = fields::title(desk.ed.map(), &[item].into());
            let w = 80.0;
            let cell = rect(x, y + 26.0, w, 34.0);
            if desk.im.text_button(pen, id(("link", item)), cell, PLUM, true, &name) {
                desk.ed.doc.select([item].into());
            }
            x += w + 8.0;
        }
    }
    if desk.ed.doc.sel.iter().all(|i| matches!(i, Item::Spawn(_))) {
        let text = "Blobs start here, and look for the place that is furthest from trouble.";
        pen.paragraph(
            text,
            v2(r.position.x + r.size.x / 2.0, r.position.y + 180.0),
            r.size.x - 60.0,
            body(21.0, rgb(PAPER_EDGE)),
        );
    }
}

/// Joints of the selected things, which are hard to click on.
fn attached(desk: &Desk) -> Vec<Item> {
    let sel = &desk.ed.doc.sel;
    let map = desk.ed.map();
    let held = |j: &JointDef| super::model::holds(j).any(|p| sel.contains(&Item::Prop(p)));
    (0..map.joints.len()).filter(|&i| held(&map.joints[i])).map(Item::Joint).collect()
}

fn field(desk: &mut Desk, pen: &mut Pen, f: &fields::Field, r: Rect2) {
    let me = id(("field", f.id));
    match f.kind {
        Kind::Number { min, max, step, unit } => {
            if desk.typing == Some(Typing::Field(f.id)) {
                return;
            }
            let value = if let Some(Value::Number(v)) = f.value { Some(v) } else { None };
            match desk.im.number(pen, me, r, value, (min, max, step), unit) {
                Number::Set(v) => desk.ed.set(f.id, Value::Number(v)),
                Number::Type => {
                    let text = value.map_or(String::new(), plain);
                    desk.ask(Typing::Field(f.id), r, text, 8, 20);
                }
                Number::None => {}
            }
        }
        Kind::Switch => {
            let on = if let Some(Value::Switch(on)) = f.value { Some(on) } else { None };
            if desk.im.switch(pen, me, rect(r.position.x, r.position.y + 1.0, r.size.x, 34.0), on) {
                desk.ed.set(f.id, Value::Switch(on != Some(true)));
            }
        }
        Kind::Choice(names) => {
            let now = if let Some(Value::Choice(i)) = f.value { Some(i) } else { None };
            if let Some(i) = desk.im.choice(pen, me, r, names, now) {
                desk.ed.set(f.id, Value::Choice(i));
            }
        }
    }
}

/// The panel while nothing is selected.
fn map_settings(desk: &mut Desk, pen: &mut Pen, r: Rect2) {
    let (x, w) = (r.position.x + 18.0, r.size.x - 36.0);
    let mut y = r.position.y + 62.0;
    pen.text("Theme", v2(x + 6.0, y), body(21.0, rgb(PAPER_EDGE)).left());
    y += 16.0;
    let themes = palette::themes();
    let per = if themes.len() > 8 { 4 } else { 3 };
    let cw = (w - (per - 1) as f32 * 8.0) / per as f32;
    let ch = cw * 9.0 / 16.0;
    let now = desk.ed.map().theme;
    for (i, &theme) in themes.iter().enumerate() {
        let cell =
            rect(x + (i % per) as f32 * (cw + 8.0), y + (i / per) as f32 * (ch + 8.0), cw, ch);
        let me = id(("theme", i));
        let act = desk.im.act(me, cell);
        let key = format!("theme:{theme:?}");
        desk.studio.map(&key, || Some(MapDef { theme, ..palette::blank() }));
        match desk.studio.pictures.get(&key) {
            Some(t) => pen.image(t, cell),
            None => pen.fill(cell, rgb(PANEL_HI)),
        }
        pen.photo(cell, now == theme, act.hot);
        desk.im.explain(me, cell, &format!("{theme:?}"), "", "");
        if act.clicked && theme != now {
            desk.ed.set_map(None, |m| m.theme = theme);
        }
    }
    y += themes.len().div_ceil(per) as f32 * (ch + 8.0) + 12.0;

    let half = desk.ed.map().half_size;
    let third = (w - 16.0) / 3.0;
    use tumblefire_core::maps::limits::*;
    let two = |r: &std::ops::RangeInclusive<f32>, step| (r.start() * 2.0, r.end() * 2.0, step);
    for (i, (label, v, range)) in [
        ("Width", half.x * 2.0, two(&HALF_WIDTH, 1.0)),
        ("Height", half.y * 2.0, two(&HALF_HEIGHT, 1.0)),
        ("Edge", desk.ed.map().kill_margin, (*KILL_MARGIN.start(), *KILL_MARGIN.end(), 0.1)),
    ]
    .into_iter()
    .enumerate()
    {
        let cell = rect(x + i as f32 * (third + 8.0), y + 18.0, third, 36.0);
        pen.text(label, v2(cell.position.x + 6.0, y + 7.0), body(19.0, rgb(PAPER_EDGE)).left());
        let me = id(("size", i));
        if desk.typing != Some(Typing::Size(i)) {
            match desk.im.number(pen, me, cell, Some(v), range, "m") {
                Number::Set(v) => desk.set_size(i, v),
                Number::Type => desk.ask(Typing::Size(i), cell, plain(v), 6, 20),
                Number::None => {}
            }
        }
        if i == 2 {
            desk.im.explain(
                me,
                cell,
                "Edge",
                &format!(
                    "Who falls this far below the arena is out. Who is this far off its side \
                     has {:.0} s to come back, and is out {:.0} m further on.",
                    MapDef::SIDE_SECONDS,
                    MapDef::SIDE_REACH
                ),
                "",
            );
        }
    }
    y += 72.0;
    let half_w = (w - 10.0) / 2.0;
    let buttons = [
        (
            "LEFT TO RIGHT",
            "Make both sides alike",
            "The right side becomes a mirror image of the left one.",
        ),
        (
            "RIGHT TO LEFT",
            "Make both sides alike",
            "The left side becomes a mirror image of the right one.",
        ),
    ];
    for (i, (label, title, text)) in buttons.into_iter().enumerate() {
        let cell = rect(x + i as f32 * (half_w + 10.0), y, half_w, 42.0);
        let me = id(("symmetric", i));
        if desk.im.text_button(pen, me, cell, PLUM, true, label) {
            desk.ed.symmetric(i == 0);
        }
        desk.im.explain(me, cell, title, text, "");
    }
    y += 56.0;
    let cell = rect(x, y, w, 42.0);
    let me = id("fill");
    let n = desk.ed.map().spawns.len();
    let errors = desk.report.notes.iter().filter(|n| n.error).flat_map(|n| n.items.iter());
    let bad: super::model::Selection =
        errors.copied().filter(|i| matches!(i, Item::Spawn(_))).collect();
    let label = if !bad.is_empty() {
        "FIND BETTER SPAWN POINTS"
    } else if n < MIN_SPAWNS {
        "PLACE MISSING SPAWN POINTS"
    } else {
        "TWO MORE SPAWN POINTS"
    };
    if y + 42.0 < r.position.y + r.size.y {
        if desk.im.text_button(
            pen,
            me,
            cell,
            if n < MIN_SPAWNS || !bad.is_empty() { ORANGE } else { PLUM },
            n < MAX_SPAWNS,
            label,
        ) {
            if bad.is_empty() {
                desk.ed.fill_spawns();
            } else {
                desk.ed.replace_spawns(&bad);
            }
        }
        desk.im.explain(
            me,
            cell,
            "Spawn points",
            "Finds places with room, far away from each other.",
            "",
        );
    }
}

// ---------------------------------------------------------------- checks

fn checks_card(desk: &mut Desk, pen: &mut Pen, r: Rect2) {
    panel(pen, &mut desk.im, r);
    let errors = desk.report.errors();
    let advice = desk.report.notes.len() - errors;
    let (icon, color, title) = match (errors, advice) {
        (0, 0) => ("check", GREEN, "READY TO PLAY".to_string()),
        (0, 1) => ("check", GREEN, "PLAYABLE, BUT...".into()),
        (0, _) => ("check", GREEN, "PLAYABLE, BUT...".into()),
        (1, _) => ("warn", RED, "ONE PROBLEM".into()),
        (n, _) => ("warn", RED, format!("{n} PROBLEMS")),
    };
    let c = r.position + v2(34.0, 30.0);
    let square = Rect2::new(c - v2(18.0, 18.0), v2(36.0, 36.0));
    pen.round(square, 0.0, rgb(color));
    sign(pen, icon, c, 11.0, rgb(INK), rgb(color));
    pen.text(&title, c + v2(30.0, 0.0), stencil(26.0, rgb(PAPER)).left());

    let shown = 3;
    let notes = desk.report.notes.clone();
    if r.contains_point(desk.im.mouse) {
        let by = desk.im.wheel as i32;
        desk.notes_scroll = (desk.notes_scroll as i32 + by).max(0) as usize;
    }
    desk.notes_scroll = desk.notes_scroll.min(notes.len().saturating_sub(shown));
    let mut y = r.position.y + 58.0;
    for (i, note) in notes.iter().enumerate().skip(desk.notes_scroll).take(shown) {
        let cell = rect(r.position.x + 12.0, y, r.size.x - 24.0, 46.0);
        let me = id(("note", i));
        let act = desk.im.act_if(me, cell, !note.items.is_empty());
        // Slips of paper from whoever inspected the site.
        pen.fill(shifted(cell, v2(3.0, 3.0)), rgb(INK));
        pen.fill(cell, mix(rgb(0xe0d6c1), rgb(PAPER_WHITE), act.hover));
        let bar = rect(cell.position.x, cell.position.y, 8.0, cell.size.y);
        pen.fill(bar, rgb(if note.error { RED } else { YELLOW }));
        let style = body(18.0, rgb(INK)).left();
        let mut lines = pen.wrap(&note.text, cell.size.x - 34.0, style);
        if lines.len() > 2 {
            lines.truncate(2);
            lines[1] += "…";
        }
        let top = cell.position.y + 23.0 - (lines.len() - 1) as f32 * 9.5;
        for (k, line) in lines.iter().enumerate() {
            pen.text(line, v2(cell.position.x + 16.0, top + k as f32 * 19.0), style);
        }
        if act.clicked {
            desk.show_items(note.items.clone());
        }
        y += 51.0;
    }
    if notes.len() > shown {
        let text =
            format!("{}–{} of {}", desk.notes_scroll + 1, desk.notes_scroll + shown, notes.len());
        pen.text(
            &text,
            r.position + v2(r.size.x - 20.0, 30.0),
            body(20.0, rgb(PAPER_EDGE)).right(),
        );
    }
    if notes.is_empty() {
        let text = "Press TEST to try it, or keep building.";
        pen.paragraph(
            text,
            r.position + v2(r.size.x / 2.0, 120.0),
            r.size.x - 60.0,
            body(22.0, rgb(PAPER_EDGE)),
        );
    }

    // How full the map is.
    let meters = desk.report.meters.clone();
    let w = (r.size.x - 28.0 - 16.0) / 3.0;
    let top = r.position.y + r.size.y - 10.0 - meters.len().div_ceil(3) as f32 * 30.0;
    for (i, m) in meters.iter().enumerate() {
        let p = v2(r.position.x + 14.0 + (i % 3) as f32 * (w + 8.0), top + (i / 3) as f32 * 30.0);
        let share = m.used as f32 / m.max as f32;
        let bad = m.used > m.max || m.used < m.min;
        let color = if bad {
            RED
        } else if share > 0.8 {
            YELLOW
        } else {
            GREEN
        };
        pen.text(m.name, p + v2(2.0, 8.0), body(18.0, rgb(PAPER_EDGE)).left());
        let text = if m.name == "Size" {
            format!("{}%", (share * 100.0).ceil())
        } else {
            format!("{}/{}", m.used, m.max)
        };
        pen.text(
            &text,
            p + v2(w - 2.0, 8.0),
            stencil(16.0, rgb(if bad { BAD } else { PAPER })).right(),
        );
        let bar = rect(p.x, p.y + 18.0, w, 8.0);
        pen.fill(bar, rgb(PAPER_EDGE));
        pen.fill(bar.grow(-1.5), rgb(INK));
        if share > 0.0 {
            let w = (w * share.min(1.0)).max(5.0);
            pen.fill(rect(p.x, p.y + 18.0, w, 8.0), rgb(color));
        }
    }
}

// ---------------------------------------------------------------- bottom

fn hint(desk: &mut Desk, pen: &mut Pen) {
    let ed = &desk.ed;
    let text = if desk.stage.running() {
        "Only a simulation: everything goes back to where it was.  Space: stop"
    } else {
        match ed.tool {
            Tool::Make(Make::Polygon) if ed.corners.is_empty() => {
                "Click where the corners should be"
            }
            Tool::Make(Make::Polygon) => "Click the first corner again, or press Enter, to finish",
            Tool::Make(m) if m.info().drawn_out => {
                "Drag to draw it, or click to place one.  Shift: more of them.  Esc: never mind"
            }
            Tool::Make(_) => "Click to place it.  Shift: more of them.  Esc: never mind",
            Tool::Link(Link::Wire) => {
                "Drag from a button to a platform.  Once more: takes the wire away"
            }
            Tool::Link(Link::Rope) => "Drag from a loose thing to where the rope should end",
            Tool::Link(_) => "Click on a loose thing",
            Tool::Select if ed.busy() => "Shift: straight, or both sides.  Alt: off the grid",
            Tool::Select if ed.doc.sel.is_empty() => {
                "Click things to change them.  Right button: move the view.  Wheel: zoom"
            }
            Tool::Select => {
                "Arrows: nudge.  Ctrl-drag: copy.  Alt-click: single parts.  Double click: what lies below"
            }
        }
    };
    let style = body(21.0, rgb(PAPER));
    let mid = (LEFT.position.x + LEFT.size.x + RIGHT.position.x) / 2.0;
    let w = pen.width(text, style) + 40.0;
    let r = rect(mid - w / 2.0 - 60.0, H - 50.0, w, 36.0);
    pen.glass(r, 18.0);
    pen.text(text, r.position + r.size / 2.0, style);

    let x = r.position.x + w + 10.0;
    desk.im.block(rect(x, H - 50.0, 124.0, 36.0));
    pen.glass(rect(x, H - 50.0, 124.0, 36.0), 18.0);
    for (i, (icon, title, key)) in
        [("minus", "Zoom out", "-"), ("fit", "Show everything", "0"), ("plus", "Zoom in", "+")]
            .into_iter()
            .enumerate()
    {
        let cell = rect(x + 2.0 + i as f32 * 40.0, H - 50.0, 40.0, 36.0);
        let me = id(("zoom", i));
        let act = desk.im.act(me, cell);
        let c = cell.position + cell.size / 2.0;
        sign(pen, icon, c, 8.0 + act.hover, mix(rgb(QUIET), rgb(YELLOW), act.hover), rgb(INK));
        desk.im.explain(me, cell, title, "", key);
        if act.clicked {
            let middle = v2(mid, H / 2.0);
            match i {
                0 => desk.stage.zoom(middle, 1.0 / 1.25),
                1 => desk.fit(false),
                _ => desk.stage.zoom(middle, 1.25),
            }
        }
    }
}
