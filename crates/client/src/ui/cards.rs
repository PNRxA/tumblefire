//! Drawing cards, large and small. A card is a bill: a sheet of paper with a stencil in a cloud
//! of paint, barrier tape that says how rare it is, and strips to tear off below.

use super::icons::{glyph, glyph_for};
use super::kit::*;
use crate::arena::brush::{Brush, dir, fade};
use crate::style::colors::{self, BAD_ON_PAPER, GOOD_ON_PAPER, PINK};
use crate::style::ink::{corners, dots, drip, gnawed, overspray, stripes};
use crate::style::paper::{scrap, tear_offs};
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::cards::{self, CardDef, CardId, Rarity};

pub const CARD: V2 = v2(350.0, 500.0);
/// Height of the strips to tear off.
const STRIPS: f32 = 34.0;

pub fn rarity(r: Rarity) -> (&'static str, Color) {
    let name = match r {
        Rarity::Common => "COMMON",
        Rarity::Uncommon => "UNCOMMON",
        Rarity::Rare => "RARE",
    };
    (name, colors::rarity(r))
}

fn card_glyph(def: Option<&CardDef>) -> (&'static str, Color, Color) {
    match def {
        Some(d) => (glyph_for(d.icon, d.name), rgb(d.color), rarity(d.rarity).1),
        // From a newer server.
        None => ("star", rgb(QUIET), rgb(GREY)),
    }
}

pub fn card_name(id: CardId) -> &'static str {
    cards::get(id).map_or("Mystery card", |c| c.name)
}
fn title(id: CardId) -> String {
    card_name(id).to_uppercase()
}
/// Upsides and downsides, on paper.
fn verdict(good: bool) -> Color {
    rgb(if good { GOOD_ON_PAPER } else { BAD_ON_PAPER })
}

/// Barrier tape inside of `bar`. Its print tells how rare a card is without the colour: nothing,
/// stripes, or the squares of a finishing line. `step` is the size of the print.
fn tape(b: &mut Brush, bar: Rect2, rarity: Rarity, color: Color, step: f32) {
    let ink = rgb(INK);
    b.poly(&corners(bar), color);
    match rarity {
        Rarity::Common => {}
        Rarity::Uncommon => stripes(b, &corners(bar), step, ink),
        Rarity::Rare => {
            let across = if bar.size.x > bar.size.y { bar.size.y } else { bar.size.x };
            let side = across / (across / step).round().max(2.0);
            let (nx, ny) = ((bar.size.x / side).ceil() as i32, (bar.size.y / side).ceil() as i32);
            for (i, j) in (0..nx).flat_map(|i| (0..ny).map(move |j| (i, j))) {
                if (i + j) % 2 == 0 {
                    let at = bar.position + v2(i as f32, j as f32) * side;
                    if let Some(square) = Rect2::new(at, v2(side, side)).intersect(bar) {
                        b.poly(&corners(square), ink);
                    }
                }
            }
        }
    }
}
fn how_rare(def: Option<&CardDef>) -> Rarity {
    def.map_or(Rarity::Common, |d| d.rarity)
}

/// A plus or a cross: which it is must not depend on telling red from green.
fn sign(pen: &mut Pen, at: V2, size: f32, good: bool) {
    pen.cached(&("sign", size, good), at, |b| {
        let (c, w) = (verdict(good), size * 0.17);
        let d = size * if good { 0.34 } else { 0.27 };
        let ends = if good { [v2(d, 0.0), v2(0.0, d)] } else { [v2(d, d), v2(d, -d)] };
        ends.into_iter().for_each(|e| b.line(-e, e, w, c));
    });
}

/// Stat lines of a card, broken to fit.
struct Rows {
    lines: Vec<(Vec<String>, bool)>,
    size: f32,
    step: f32,
}

/// As large as they fit, `from` at most.
fn fit(pen: &Pen, lines: &[(&str, bool)], room: V2, gap: f32, from: f32) -> Rows {
    let mut size = from;
    loop {
        let style = body(size, Color::WHITE);
        let rows: Vec<_> =
            lines.iter().map(|&(t, good)| (pen.wrap(t, room.x, style), good)).collect();
        let count: usize = rows.iter().map(|(r, _): &(Vec<String>, bool)| r.len()).sum();
        let step = size * 1.12;
        if size <= 14.0 || count as f32 * step + rows.len() as f32 * gap <= room.y {
            return Rows { lines: rows, size, step };
        }
        size -= 1.0;
    }
}

/// The front of a card, `CARD` big, centred on the origin. `owned` is how many copies the player
/// already has.
pub fn front(pen: &mut Pen, id: CardId, hover: f32, owned: usize) {
    let def = cards::get(id);
    let (icon, color, _) = card_glyph(def);
    let seed = id.0 as u32 * 37 + 5;
    let r = Rect2::new(-CARD / 2.0, CARD);
    let sheet = rect(r.position.x, r.position.y, CARD.x, CARD.y - STRIPS);
    let foot = sheet.end().y;
    let pic = rect(r.position.x + 13.0, r.position.y + 13.0, CARD.x - 26.0, 192.0);
    let c = pic.center() + v2(0.0, -7.0);
    let (ink, paper) = (rgb(INK), rgb(PAPER));

    pen.sheet_shadow(r, 10.0 + 14.0 * hover);
    if hover > 0.01 {
        // They flutter.
        let mut b = Brush::default();
        let t = time() * 2.0;
        tear_offs(&mut b, r, foot, paper, seed, |i| 3.0 * hover * (t + i as f32).sin());
        pen.mesh(&b);
    }
    pen.cached(&("card", id.0, hover > 0.01), V2::ZERO, |b| {
        if hover <= 0.01 {
            tear_offs(b, r, foot, paper, seed, |_| 0.0);
        }
        scrap(b, sheet, 6.0, seed, paper);
        // Picture: ink, dots of the card's colour, and a cloud from the can.
        scrap(b, pic, 5.0, seed + 2, ink);
        dots(b, pic.grow(-8.0), 13.0, mix(ink, color, 0.72), |x, y| {
            (v2((x - 0.5) * 1.5, y - 0.47).length() * 1.45 - 0.40).max(0.0)
        });
        overspray(b, c, 72.0, color, seed);
        let cloud: Vec<V2> = (0..48)
            .map(|i| {
                let a = i as f32 * TAU / 48.0;
                let wave = (a * 3.0 + seed as f32).sin() * 3.0 + (a * 7.0).sin() * 1.6;
                c + dir(a) * (76.0 + wave)
            })
            .collect();
        b.star(c, &cloud, color, color);
        for i in 0..4u32 {
            let x = -56.0 + 37.0 * i as f32 + 12.0 * hash(seed + i);
            let y = c.y + (75.0f32 * 75.0 - x * x).max(0.0).sqrt() * 0.9;
            drip(b, v2(x, y), 8.0 + 20.0 * hash(seed + i * 5), 7.0, color);
        }
    });
    // The stencil slipped a little on the second pass.
    let s = 55.0 + 4.0 * hover;
    glyph(pen, icon, c + v2(4.0, 5.0), s, paper, color);
    glyph(pen, icon, c, s, ink, color);

    let tape_y = pic.end().y - 3.0;
    let rare = how_rare(def);
    let (label, paint) = rarity(rare);
    pen.at(v2(0.0, tape_y), 0.03, V2::ONE, |pen| {
        let style = display(24.0, ink);
        let w = pen.width(label, style) + 28.0;
        pen.cached(&("rarity", label), V2::ZERO, |b| {
            let bar = |w: f32| Rect2::new(v2(-w, -31.0) / 2.0, v2(w, 31.0));
            let all = bar(CARD.x + 8.0);
            b.poly(&corners(all.grow(2.5)), ink);
            tape(b, all, rare, paint, 15.0);
            b.poly(&corners(bar(w)), paint);
        });
        pen.text(label, V2::ZERO, style);
    });
    let name_y = tape_y + 45.0;
    pen.text_fit(&title(id), v2(0.0, name_y), CARD.x - 36.0, stencil(42.0, ink));
    if owned > 0 {
        pen.burst(&format!("x{}", owned + 1), r.position + v2(CARD.x - 22.0, 20.0), 38.0);
    }
    let Some(def) = def else { return };
    pen.cached(&"card line", v2(0.0, name_y + 22.0), |b| {
        b.taper(v2(-148.0, 1.0), v2(150.0, -1.0), 4.0, 2.5, ink);
    });

    let top = name_y + 33.0;
    let flavour = body(19.0, fade(ink, 0.78));
    let flavour_h = pen.wrap(def.description, CARD.x - 48.0, flavour).len() as f32 * 24.0;
    let room = v2(CARD.x - 78.0, foot - 12.0 - top - flavour_h);
    let rows = fit(pen, def.lines, room, 2.0, 27.0);
    let x = r.position.x + 24.0;
    let mut y = top + rows.step / 2.0;
    for (lines, good) in &rows.lines {
        sign(pen, v2(x + 9.0, y), rows.size, *good);
        for line in lines {
            pen.text(line, v2(x + 28.0, y), body(rows.size, verdict(*good)).left());
            y += rows.step;
        }
        y += 2.0;
    }
    let end = y - rows.step / 2.0;
    pen.paragraph(def.description, v2(0.0, (end + foot - 6.0) / 2.0), CARD.x - 48.0, flavour);
}

/// The back of a card: a bill that has been turned over, sealed with barrier tape.
pub fn back(pen: &mut Pen) {
    let r = Rect2::new(-CARD / 2.0, CARD);
    pen.sheet_shadow(r, 12.0);
    pen.cached(&"card back", V2::ZERO, |b| {
        scrap(b, r, 8.0, 4, rgb(PAPER));
        scrap(b, r.grow(-14.0), 6.0, 6, rgb(INK));
        dots(b, r.grow(-22.0), 15.0, rgb(0x8f1c48), |x, y| {
            (v2((x - 0.5) * 1.3, y - 0.46).length() * 1.5 - 0.42).max(0.0)
        });
        let c = v2(0.0, -30.0);
        overspray(b, c, 104.0, rgb(PINK), 12);
        let cloud: Vec<V2> = (0..56)
            .map(|i| i as f32 * TAU / 56.0)
            .map(|a| c + dir(a) * (110.0 + (a * 3.0).sin() * 4.0 + (a * 8.0).sin() * 2.0))
            .collect();
        b.star(c, &cloud, rgb(PINK), rgb(PINK));
        for (x, long) in [(-70.0, 34.0), (-22.0, 16.0), (30.0, 48.0), (74.0, 22.0)] {
            let y = c.y + (108.0f32 * 108.0 - x * x).sqrt() * 0.94;
            drip(b, v2(x, y), long, 10.0, rgb(PINK));
        }
        for (y, turn) in [(-200.0, 0.16), (190.0, -0.1)] {
            let xf = crate::arena::brush::Xf::new(v2(0.0, y), turn);
            let bar = |h: f32| {
                let all = xf.all(&corners(rect(-260.0, -h / 2.0, 520.0, h)));
                crate::arena::brush::clip(&all, &corners(r.grow(-4.0)))
            };
            b.poly(&bar(39.0), rgb(INK));
            b.poly(&bar(33.0), rgb(YELLOW));
            stripes(b, &bar(33.0), 18.0, rgb(INK));
        }
    });
    let c = v2(0.0, -30.0);
    glyph(pen, "skull", c + v2(5.0, 7.0), 70.0, rgb(PAPER), rgb(PINK));
    glyph(pen, "skull", c, 70.0, rgb(INK), rgb(PINK));
    pen.text("NO PEEKING", v2(0.0, 142.0), stencil(38.0, rgb(PAPER)));
}

/// A card mid-flip: `t` from 0 (back) to 1 (front).
pub fn flipping(pen: &mut Pen, id: CardId, t: f32, hover: f32, owned: usize) {
    let angle = smooth(t) * PI;
    let width = angle.cos().abs().max(0.02);
    let lift = 1.0 + 0.08 * angle.sin();
    pen.at(V2::ZERO, 0.0, v2(width * lift, lift), |pen| {
        if angle < PI / 2.0 { back(pen) } else { front(pen, id, hover, owned) }
    });
}

/// A small tile with just the icon, `size` wide.
pub fn chip(pen: &mut Pen, id: CardId, center: V2, size: f32, count: usize) {
    let def = cards::get(id);
    let (icon, color, frame) = card_glyph(def);
    let fill = mix(color, rgb(PAPER), 0.25);
    // Along the lower edge, if there is room for it.
    let foot = if size < 34.0 { 0.0 } else { size * 0.16 };
    pen.cached(&("chip", id.0, size), center, |b| {
        let seed = id.0 as u32 * 7;
        let r = Rect2::new(v2(size, size) / -2.0, v2(size, size));
        let square =
            |grow: f32, bite: f32| gnawed(&corners(r.grow(grow)), size * bite, size * 0.4, seed);
        b.star(V2::ZERO, &square(1.5, 0.08), rgb(INK), rgb(INK));
        b.star(V2::ZERO, &square(-size * 0.07, 0.06), fill, fill);
        if foot > 0.0 {
            let w = size * 0.94;
            let bar = rect(-w / 2.0, size * 0.47 - foot, w, foot);
            b.poly(&corners(rect(-w / 2.0, bar.position.y - 2.0, w, 3.0)), rgb(INK));
            tape(b, bar, how_rare(def), frame, foot / 2.0);
        }
    });
    let s = if foot > 0.0 { 0.355 } else { 0.41 };
    glyph(pen, icon, center - v2(0.0, foot * 0.5), size * s, rgb(INK), fill);
    if count > 1 {
        let r = (size * 0.3).max(9.0).min(14.0f32.max(size * 0.22));
        pen.burst(&count.to_string(), center + v2(size * 0.4, size * 0.36), r);
    }
}

/// The paper that rows and tiles are printed on, with barrier tape for the rarity on the left.
fn slip(pen: &mut Pen, id: CardId, r: Rect2, wide: f32, hot: bool) {
    let def = cards::get(id);
    let (_, color, frame) = card_glyph(def);
    pen.cached(&("slip", id.0, r.size, hot), r.position, |b| {
        let r = Rect2::new(V2::ZERO, r.size);
        let seed = id.0 as u32 * 13;
        let depth = (r.size.y * 0.05).clamp(2.0, 5.0);
        if hot {
            scrap(b, r.grow(5.0), depth, seed + 1, rgb(YELLOW));
        }
        scrap(b, r, depth, seed, rgb(if hot { 0xfffaec } else { PAPER }));
        let half = rect(r.size.x * 0.55, 4.0, r.size.x * 0.45 - 6.0, r.size.y - 8.0);
        dots(b, half, 12.0, mix(rgb(PAPER), color, 0.35), |x, y| {
            (x * 0.6 + y * 0.3 - 0.4).max(0.0)
        });
        let bar = rect(3.0, 3.0, wide - 4.0, r.size.y - 6.0);
        b.poly(&corners(bar.grow(1.5)), rgb(INK));
        tape(b, bar, how_rare(def), frame, 8.0);
    });
}

/// Words that run on from line to line, upsides and downsides keeping their colours, as large as
/// they fit into `room` around `mid`. With `commas`, or else a gap between two effects.
fn run_on(pen: &mut Pen, def: &CardDef, mid: V2, room: V2, sizes: (f32, f32), commas: bool) {
    let mut size = sizes.0;
    let (words, step) = loop {
        let step = size * 1.14;
        let mut words = vec![];
        let (mut x, mut line) = (0.0, 0);
        for (i, (text, good)) in def.lines.iter().enumerate() {
            let style = body(size, verdict(*good)).left();
            let next = def.lines.get(i + 1).filter(|_| commas).map(|l| l.0);
            let sentence = |t: &str| t.starts_with(char::is_uppercase);
            let comma = next.map_or("", |t| if sentence(t) { "." } else { "," });
            // Keep it in one piece if the next line has room for that.
            let whole = pen.width(text, style);
            if !commas && x > 0.0 && x + whole > room.x && whole <= room.x {
                (x, line) = (0.0, line + 1);
            }
            for word in format!("{text}{comma}").split(' ') {
                let w = pen.width(word, style);
                if x > 0.0 && x + w > room.x {
                    (x, line) = (0.0, line + 1);
                }
                words.push((word.to_string(), style, v2(x, line as f32 * step)));
                x += w + size * 0.27;
            }
            if !commas {
                x += size * 0.65;
            }
        }
        if size <= sizes.1 || (line + 1) as f32 * step <= room.y {
            break (words, line as f32 * step);
        }
        size -= 1.0;
    };
    for (word, style, at) in words {
        pen.text(&word, mid + at - v2(0.0, step / 2.0), style);
    }
}

/// Icon, name and stat lines side by side, `r.size.y` about 110.
pub fn row(pen: &mut Pen, id: CardId, r: Rect2, count: usize, hover: f32) {
    slip(pen, id, r, 16.0, hover > 0.5);
    let icon = r.size.y - 34.0;
    let x = r.position.x + 26.0 + icon / 2.0;
    let mid = r.center().y;
    chip(pen, id, v2(x, mid), icon, count);
    let left = r.position.x + 42.0 + icon;
    let room = r.end().x - left - 14.0;
    let name = r.position.y + 7.0 + r.size.y * 0.2;
    pen.text_fit(&title(id), v2(left, name), room, display(26.0, rgb(INK)).left());
    let Some(def) = cards::get(id) else { return };
    let (top, foot) = (name + 14.0, r.end().y - 7.0);
    let at = v2(left, (top + foot) / 2.0);
    run_on(pen, def, at, v2(room, foot - top), (20.0, 13.0), false);
}

/// A wide version of the front, for when there is no space for proper cards: `r.size` about
/// 430 to 580 by 200. Everything on it can be read from a couch.
pub fn tile(pen: &mut Pen, id: CardId, r: Rect2, owned: usize, hot: bool) {
    slip(pen, id, r, 20.0, hot);
    let (x, y) = (r.position.x + 32.0, r.position.y + 14.0);
    let icon = 62.0;
    chip(pen, id, v2(x + icon / 2.0, y + icon / 2.0), icon, 1);
    let left = x + icon + 16.0;
    let room = r.end().x - left - 16.0;
    pen.text_fit(&title(id), v2(left, y + 20.0), room, stencil(34.0, rgb(INK)).left());
    let Some(def) = cards::get(id) else { return };
    let (label, paint) = rarity(def.rarity);
    let style = display(16.0, rgb(INK));
    let w = pen.width(label, style) + 14.0;
    pen.fill(rect(left, y + 39.0, w, 21.0), paint);
    pen.text(label, v2(left + w / 2.0, y + 49.5), style);
    if owned > 0 {
        let at = v2(r.end().x - 16.0, y + 49.0);
        pen.text(&format!("you have {owned}"), at, body(19.0, rgb(INK)).right());
    }

    let (top, bottom) = (y + icon + 10.0, r.end().y - 12.0);
    // Many effects share lines, so that they need not be tiny.
    let columns = if def.lines.len() > 4 { 2 } else { 1 };
    let across = (r.end().x - 16.0 - x) / columns as f32;
    let width = across - 32.0;
    let mut size = 27.0;
    let rows = loop {
        let style = body(size, Color::WHITE);
        let rows: Vec<_> =
            def.lines.iter().map(|&(t, good)| (pen.wrap(t, width, style), good)).collect();
        let count = rows.iter().map(|(l, _)| l.len()).sum::<usize>().div_ceil(columns);
        let whole = columns == 1 || rows.iter().all(|(l, _)| l.len() == 1);
        if size <= 14.0 || whole && count as f32 * size * 1.14 <= bottom - top {
            break rows;
        }
        size -= 1.0;
    };
    let step = size * 1.14;
    let count = rows.iter().map(|(l, _)| l.len()).sum::<usize>().div_ceil(columns);
    let mut at = (top + bottom - (count as f32 - 1.0) * step) / 2.0;
    for (i, (lines, good)) in rows.into_iter().enumerate() {
        let x = x + (i % columns) as f32 * across;
        sign(pen, v2(x + 12.0, at), size, good);
        for line in lines {
            pen.text(&line, v2(x + 32.0, at), body(size, verdict(good)).left());
            at += step;
        }
        if columns == 2 && i % 2 == 0 {
            at -= step;
        }
    }
}

/// Icon and name with what it does below, `r.size` about 280 to 360 by 76.
pub fn line(pen: &mut Pen, id: CardId, r: Rect2, hot: bool) {
    slip(pen, id, r, 11.0, hot);
    let icon = (r.size.y - 14.0).min(44.0);
    let mid = r.center().y;
    chip(pen, id, v2(r.position.x + 24.0 + icon / 2.0, mid), icon, 1);
    let left = r.position.x + 34.0 + icon;
    let room = r.end().x - left - 10.0;
    let (top, foot) = (r.position.y + 6.0, r.end().y - 6.0);
    pen.text_fit(&title(id), v2(left, top + 11.0), room, display(19.0, rgb(INK)).left());
    if let Some(def) = cards::get(id) {
        let top = top + 21.0;
        let at = v2(left, (top + foot) / 2.0);
        run_on(pen, def, at, v2(room, foot - top), (18.0, 12.0), true);
    }
}
