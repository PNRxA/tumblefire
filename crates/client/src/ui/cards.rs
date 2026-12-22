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

    let lines = def.lines;
    let step = if lines.len() > 3 { 28.0 } else { 34.0 };
    let top = y + 90.0;
    for (i, (text, good)) in lines.iter().enumerate() {
        let y = top + i as f32 * step;
        let color = rgb(if *good { 0x8fe57f } else { 0xff8f8f });
        let style = body(24.0, color);
        let w = pen.width(text, style).min(face.size.x - 70.0);
        let x = -w / 2.0 - 4.0;
        let (d, m) = (if *good { -1.0 } else { 1.0 }, v2(x - 8.0, y));
        pen.poly(&[m + v2(-8.0, -5.0 * d), m + v2(0.0, 7.0 * d), m + v2(8.0, -5.0 * d)], color);
        pen.text_fit(text, v2(x + 8.0, y), face.size.x - 70.0, style.left());
    }
    let flavour = body(20.0, rgb(LILAC));
    let bottom = face.position.y + face.size.y;
    let after = top + lines.len() as f32 * step - 12.0;
    pen.paragraph(
        def.description,
        v2(0.0, (after + bottom - 6.0) / 2.0),
        face.size.x - 44.0,
        flavour,
    );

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
    let inner = mix(color, rgb(INK), 0.25);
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
    // Upsides and downsides run on, wrapped by hand to keep their colours.
    let (mut px, mut y) = (left, mid + 6.0);
    for (text, good) in def.lines {
        let style = body(18.0, rgb(if *good { 0x8fe57f } else { 0xff8f8f })).left();
        let w = pen.width(text, style);
        if px > left && px + w > left + room {
            (px, y) = (left, y + 24.0);
        }
        pen.text(text, v2(px, y), style);
        px += w + 16.0;
    }
}
