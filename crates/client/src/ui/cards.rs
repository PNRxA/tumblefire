//! Drawing cards, large and small.

use super::icons::{glyph, glyph_for};
use super::kit::*;
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::cards::{self, CardDef, CardId, Rarity};

pub const CARD: V2 = v2(350.0, 500.0);

pub fn rarity(r: Rarity) -> (&'static str, Color) {
    match r {
        Rarity::Common => ("COMMON", rgb(0xa9b4e0)),
        Rarity::Uncommon => ("UNCOMMON", rgb(0x3fd6a8)),
        Rarity::Rare => ("RARE", rgb(0xffb52e)),
    }
}

fn card_glyph(def: Option<&CardDef>) -> (&'static str, Color, Color) {
    match def {
        Some(d) => (glyph_for(d.icon, d.name), rgb(d.color), rarity(d.rarity).1),
        // From a newer server.
        None => ("star", rgb(GREY), rgb(GREY)),
    }
}

/// `color`, dark enough to put something light on it.
fn backing(color: Color) -> Color {
    let light = 0.3 * color.r + 0.59 * color.g + 0.11 * color.b;
    mix(color, rgb(INK), 0.1 + 0.55 * (light - 0.5).max(0.0))
}

pub fn card_name(id: CardId) -> &'static str {
    cards::get(id).map_or("Mystery card", |c| c.name)
}

/// The front of a card, `CARD` big, centred on the origin. `owned` is how many copies the player
/// already has.
pub fn front(pen: &mut Pen, id: CardId, hover: f32, owned: usize) {
    let def = cards::get(id);
    let (icon, color, frame) = card_glyph(def);
    let half = CARD / 2.0;
    let all = Rect2::new(-half, CARD);
    let is_rare = def.is_some_and(|d| d.rarity == Rarity::Rare);

    if is_rare {
        for i in 0..3 {
            let g = 8.0 + i as f32 * 9.0 + (time() * 3.0).sin() * 3.0;
            pen.round(all.grow(g), 34.0 + g, frame.with_alpha(0.13));
        }
    }
    let shadow =
        Some((22.0 + 14.0 * hover, v2(0.0, 12.0 + 14.0 * hover), Color::BLACK.with_alpha(0.4)));
    pen.boxed(all, 34.0, Some(frame.darkened(0.45)), None, shadow);
    pen.round(rect(-half.x, -half.y, CARD.x, CARD.y - 9.0), 34.0, frame);
    let face = rect(-half.x + 13.0, -half.y + 13.0, CARD.x - 26.0, CARD.y - 35.0);
    pen.round(face, 23.0, mix(rgb(0x241d3a), color, 0.10));

    // Picture: a burst of rays in the card's colour.
    let pic = rect(face.position.x, face.position.y, face.size.x, 196.0);
    pen.round(pic, 23.0, mix(rgb(INK), color, 0.42));
    let c = pic.center() + v2(0.0, 6.0);
    let spin = time() * (0.12 + 0.35 * hover);
    for i in 0..12 {
        let a = i as f32 / 12.0 * TAU + spin;
        let r = 90.0;
        let (l, h) = (V2::from_angle(a - 0.13), V2::from_angle(a + 0.13));
        pen.poly(&[c, c + l * r, c + h * r], color.with_alpha(0.28));
    }
    let bob = v2(0.0, (time() * 2.2 + color.r * 9.0).sin() * 3.0);
    let badge = 66.0 + 5.0 * hover;
    pen.circle(c + v2(0.0, 6.0), badge, rgb(INK).with_alpha(0.5));
    pen.circle(c, badge, rgb(CREAM));
    let color = backing(color);
    pen.circle(c, badge - 6.0, color);
    glyph(pen, icon, c + bob + v2(0.0, 3.0), badge * 0.6, rgb(INK).with_alpha(0.45), color);
    glyph(pen, icon, c + bob, badge * 0.6, rgb(CREAM), color);

    let Some(def) = def else {
        pen.text("Mystery card", v2(0.0, 0.0), display(34.0, rgb(CREAM)));
        return;
    };
    // Rarity ribbon over the lower edge of the picture.
    let (label, _) = rarity(def.rarity);
    let style = display(19.0, rgb(INK));
    let w = pen.width(label, style) + 36.0;
    let y = pic.position.y + pic.size.y;
    pen.round(rect(-w / 2.0, y - 16.0, w, 32.0), 16.0, frame);
    pen.text(label, v2(0.0, y), style);

    pen.text_fit(def.name, v2(0.0, y + 47.0), face.size.x - 30.0, display(37.0, rgb(CREAM)));

    // Stat lines, as large as they fit; the flavour text gets what is left.
    let bottom = face.position.y + face.size.y - 8.0;
    let width = face.size.x - 62.0;
    let flavour = body(19.0, rgb(LILAC));
    let flavour_h = pen.wrap(def.description, face.size.x - 40.0, flavour).len() as f32 * 24.0;
    let top = y + 74.0;
    let mut size = 24.0;
    let gap = if def.lines.len() > 3 { 2.0 } else { 7.0 };
    let (rows, step) = loop {
        let style = body(size, Color::WHITE);
        let rows: Vec<(Vec<String>, bool)> =
            def.lines.iter().map(|&(t, good)| (pen.wrap(t, width, style), good)).collect();
        let count: usize = rows.iter().map(|(r, _)| r.len()).sum();
        let step = size * 1.18;
        let gaps = (rows.len() - 1) as f32 * gap;
        if size <= 15.0 || count as f32 * step + gaps + flavour_h + 12.0 < bottom - top {
            break (rows, step);
        }
        size -= 1.0;
    };
    let mut at = top + step / 2.0;
    for (lines, good) in &rows {
        let color = rgb(if *good { 0x8fe57f } else { 0xff8f8f });
        let style = body(size, color);
        let w = lines.iter().map(|l| pen.width(l, style)).fold(0.0, f32::max);
        let d = if *good { -1.0 } else { 1.0 };
        let m = v2(-w / 2.0 - 10.0, at);
        pen.poly(&[m + v2(-7.0, -5.0 * d), m + v2(0.0, 7.0 * d), m + v2(7.0, -5.0 * d)], color);
        for line in lines {
            pen.text(line, v2(8.0, at), style);
            at += step;
        }
        at += gap;
    }
    let middle = (at - step / 2.0 + bottom) / 2.0;
    pen.paragraph(def.description, v2(0.0, middle), face.size.x - 40.0, flavour);

    if owned > 0 {
        let at = v2(half.x - 24.0, -half.y + 24.0);
        pen.circle(at, 31.0, rgb(INK));
        pen.circle(at, 26.0, rgb(YELLOW));
        pen.text(&format!("x{}", owned + 1), at, display(26.0, rgb(INK)));
    }
}

/// The back of a card.
pub fn back(pen: &mut Pen) {
    let half = CARD / 2.0;
    let shadow = Some((22.0, v2(0.0, 12.0), Color::BLACK.with_alpha(0.4)));
    pen.boxed(Rect2::new(-half, CARD), 34.0, Some(rgb(0x2a2148)), None, shadow);
    pen.round(rect(-half.x, -half.y, CARD.x, CARD.y - 9.0), 34.0, rgb(0x6a56b5));
    let face = rect(-half.x + 13.0, -half.y + 13.0, CARD.x - 26.0, CARD.y - 35.0);
    pen.round(face, 23.0, rgb(0x43367a));
    for i in 0..10 {
        let a = i as f32 / 10.0 * TAU;
        let (l, h) = (V2::from_angle(a - 0.16), V2::from_angle(a + 0.16));
        pen.poly(&[l * 40.0, l * 150.0, h * 150.0, h * 40.0], rgb(0x6a56b5).with_alpha(0.45));
    }
    pen.circle(V2::ZERO, 84.0, rgb(0x6a56b5));
    pen.circle(V2::ZERO, 72.0, rgb(ORANGE));
    glyph(pen, "flame", v2(0.0, -2.0), 46.0, rgb(CREAM), rgb(ORANGE));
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
    let (icon, color, frame) = card_glyph(cards::get(id));
    let r = |s: f32| Rect2::new(center - v2(s, s) / 2.0, v2(s, s));
    pen.round(r(size), size * 0.28, frame);
    let edge = (size * 0.09).max(2.0);
    let inner = mix(backing(color), rgb(INK), 0.15);
    pen.round(r(size - edge * 2.0), size * 0.2, inner);
    glyph(pen, icon, center, size * 0.29, rgb(CREAM), inner);
    if count > 1 {
        let at = center + v2(size * 0.4, size * 0.38);
        let r = (size * 0.27).max(8.0).min(13.0f32.max(size * 0.2));
        pen.circle(at, r + 1.5, rgb(INK));
        pen.circle(at, r, rgb(YELLOW));
        pen.text(&count.to_string(), at, display(r * 1.45, rgb(INK)));
    }
}

/// Icon, name and stat lines side by side, `r.size.y` about 110.
pub fn row(pen: &mut Pen, id: CardId, r: Rect2, count: usize, hover: f32) {
    let def = cards::get(id);
    let (_, color, frame) = card_glyph(def);
    pen.boxed(
        r,
        20.0,
        Some(mix(rgb(0x241d3a), color, 0.12 + 0.12 * hover)),
        Some((4.0, frame)),
        None,
    );
    let icon = r.size.y - 34.0;
    let x = r.position.x + 18.0 + icon / 2.0;
    let mid = r.center().y;
    chip(pen, id, v2(x, mid), icon, count);
    let left = r.position.x + 34.0 + icon;
    let room = r.size.x - 52.0 - icon;
    pen.text_fit(card_name(id), v2(left, mid - 24.0), room, display(26.0, rgb(CREAM)).left());
    let Some(def) = def else { return };
    // Upsides and downsides run on, word by word to keep their colours, as large as they fit.
    let height = r.size.y - 50.0;
    let mut size = 18.0;
    loop {
        let step = size * 1.2;
        let mut words = vec![];
        let (mut px, mut line) = (0.0, 0);
        for (text, good) in def.lines {
            let style = body(size, rgb(if *good { 0x8fe57f } else { 0xff8f8f })).left();
            // Keep it in one piece if the next line has room for that.
            let whole = pen.width(text, style);
            if px > 0.0 && px + whole > room && whole <= room {
                (px, line) = (0.0, line + 1);
            }
            for word in text.split(' ') {
                let w = pen.width(word, style);
                if px > 0.0 && px + w > room {
                    (px, line) = (0.0, line + 1);
                }
                words.push((word, style, v2(px, line as f32 * step)));
                px += w + size * 0.27;
            }
            px += size * 0.65;
        }
        if size <= 12.0 || (line + 1) as f32 * step <= height {
            let used = (line + 1) as f32 * step;
            let top = mid - 8.0 + (height - used).min(step) * 0.5 + step * 0.5 - 2.0;
            for (word, style, at) in words {
                pen.text(word, v2(left, top) + at, style);
            }
            break;
        }
        size -= 1.0;
    }
}

/// A wide version of the front, for when there is no space for proper cards: `r.size` about
/// 430 to 580 by 200. Everything on it can be read from a couch.
pub fn tile(pen: &mut Pen, id: CardId, r: Rect2, owned: usize, hot: bool) {
    let def = cards::get(id);
    let (_, color, frame) = card_glyph(def);
    pen.round(r, 24.0, frame);
    let face = r.grow(-5.0);
    pen.round(face, 20.0, mix(rgb(0x241d3a), color, if hot { 0.26 } else { 0.12 }));
    let (x, y) = (r.position.x + 18.0, r.position.y + 14.0);
    let icon = 62.0;
    chip(pen, id, v2(x + icon / 2.0, y + icon / 2.0), icon, 1);
    let left = x + icon + 16.0;
    let room = r.end().x - left - 16.0;
    pen.text_fit(card_name(id), v2(left, y + 20.0), room, display(33.0, rgb(CREAM)).left());
    let Some(def) = def else { return };
    let (label, color) = rarity(def.rarity);
    pen.text(label, v2(left, y + 49.0), display(16.0, color).left());
    if owned > 0 {
        let at = v2(r.end().x - 16.0, y + 49.0);
        pen.text(&format!("you have {owned}"), at, body(17.0, rgb(YELLOW)).right());
    }

    let (top, bottom) = (y + icon + 10.0, r.end().y - 12.0);
    // Many effects share lines, so that they need not be tiny.
    let columns = if def.lines.len() > 4 { 2 } else { 1 };
    let across = (r.size.x - 34.0) / columns as f32;
    let width = across - 32.0;
    let mut size = 25.0;
    let rows = loop {
        let style = body(size, Color::WHITE);
        let rows: Vec<_> =
            def.lines.iter().map(|&(t, good)| (pen.wrap(t, width, style), good)).collect();
        let count = rows.iter().map(|(l, _)| l.len()).sum::<usize>().div_ceil(columns);
        let whole = columns == 1 || rows.iter().all(|(l, _)| l.len() == 1);
        if size <= 14.0 || whole && count as f32 * size * 1.16 <= bottom - top {
            break rows;
        }
        size -= 1.0;
    };
    let step = size * 1.16;
    let count = rows.iter().map(|(l, _)| l.len()).sum::<usize>().div_ceil(columns);
    let mut at = (top + bottom - (count as f32 - 1.0) * step) / 2.0;
    for (i, (lines, good)) in rows.into_iter().enumerate() {
        let x = x + (i % columns) as f32 * across;
        let color = rgb(if good { 0x8fe57f } else { 0xff8f8f });
        let d = if good { -1.0 } else { 1.0 };
        let m = v2(x + 12.0, at);
        pen.poly(&[m + v2(-8.0, -5.0 * d), m + v2(0.0, 8.0 * d), m + v2(8.0, -5.0 * d)], color);
        for line in lines {
            pen.text(&line, v2(x + 32.0, at), body(size, color).left());
            at += step;
        }
        if columns == 2 && i % 2 == 0 {
            at -= step;
        }
    }
}

/// Icon and name with what it does in one line below, `r.size` about 280 by 60.
pub fn line(pen: &mut Pen, id: CardId, r: Rect2, hot: bool) {
    let def = cards::get(id);
    let (_, color, frame) = card_glyph(def);
    let fill = mix(rgb(0x241d3a), color, if hot { 0.4 } else { 0.12 });
    pen.boxed(r, 13.0, Some(fill), Some((2.0, frame)), None);
    let icon = (r.size.y - 14.0).min(44.0);
    let mid = r.center().y;
    chip(pen, id, v2(r.position.x + 24.0 + icon / 2.0, mid), icon, 1);
    let left = r.position.x + 34.0 + icon;
    let room = r.end().x - left - 10.0;
    pen.text_fit(card_name(id), v2(left, mid - 13.0), room, display(19.0, rgb(CREAM)).left());
    let Some(def) = def else { return };
    // In as many as two lines, as large as they fit.
    let mut size = 15.0;
    let words = loop {
        let mut words = vec![];
        let (mut x, mut row) = (0.0, 0);
        for (i, (text, good)) in def.lines.iter().enumerate() {
            let style = body(size, rgb(if *good { 0x8fe57f } else { 0xff8f8f })).left();
            let comma = if i + 1 < def.lines.len() { "," } else { "" };
            for word in format!("{text}{comma}").split(' ') {
                let w = pen.width(word, style);
                if x > 0.0 && x + w > room {
                    (x, row) = (0.0, row + 1);
                }
                words.push((word.to_string(), v2(x, row as f32), style));
                x += w + size * 0.27;
            }
        }
        if size <= 10.0 || row < 2 {
            break words;
        }
        size -= 1.0;
    };
    let rows = words.last().map_or(0.0, |w| w.1.y);
    for (word, at, style) in words {
        let y = mid + 11.0 + (at.y - rows / 2.0) * size * 1.05;
        pen.text(&word, v2(left + at.x, y), style);
    }
}
