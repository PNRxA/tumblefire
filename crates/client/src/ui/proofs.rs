//! `--proof=<sheet>`: everything of one kind side by side, for whoever draws it. Not reachable
//! from the menus. `--tab=<n>` turns the pages of those with cards.

use super::Ctx;
use super::blob::{Pose, blob};
use super::cards;
use super::icons::{glyph, glyph_for};
use super::kit::*;
use super::wardrobe::{Stage, sample};
use crate::arena::brush::{Brush, Xf};
use crate::arena::tags;
use crate::progress::goals::{Item, Slot};
use godot::classes::Control;
use godot::prelude::*;
use std::collections::BTreeMap;
use tumblefire_core::cards::CARDS;
use tumblefire_core::protocol::PlayerLook;

/// The sheets there are.
pub const SHEETS: [&str; 18] = [
    "brand", "hats", "faces", "moods", "patterns", "small", "crowd", "trails", "pops", "poses",
    "icons", "chips", "fronts", "tiles", "rows", "lines", "emotes", "symbols",
];

const SYMBOLS: &[&str] = &[
    "heart",
    "plus",
    "drop",
    "bounce",
    "scatter",
    "moon",
    "feather",
    "bomb",
    "rocket",
    "skull",
    "flame",
    "snow",
    "shield",
    "jump",
    "speed",
    "magazine",
    "bullet",
    "reload",
    "target",
    "split",
    "pierce",
    "weight",
    "pulse",
    "clock",
    "eye",
    "bolt",
    "fist",
    "shrink",
    "grow",
    "saw",
    "gun",
    "ringout",
    "crate",
    "hourglass",
    "life",
    "trophy",
    "people",
    "chat",
    "check",
    "cross",
    "left",
    "right",
    "cards",
    "crown",
    "star",
    "flask",
    "ramming",
    "stomp",
    "orbit",
    "magnet",
    "swap",
    "twin",
    "ghost",
    "wreck",
    "cart",
];

pub fn build(ctx: &Ctx, root: &Gd<Control>, sheet: &str) {
    let sheet = sheet.to_string();
    let mut stages: BTreeMap<u8, Stage> = BTreeMap::new();
    let page = ctx.shared.borrow().extra.codex;
    sketch(ctx, root, rect(0.0, 0.0, W, H), move |pen| {
        pen.fill(rect(0.0, 0.0, W, H), rgb(0x7d7469));
        pen.fill(rect(W / 2.0, 0.0, W / 2.0, H), rgb(0x4a4650));
        let look = |i: usize| PlayerLook { color: i as u8 % 8, face: 1, ..Default::default() };
        let note = |pen: &mut Pen, at: V2, text: &str| {
            pen.text_fit(text, at, 190.0, body(20.0, rgb(PAPER)));
        };
        let place = |i: usize, columns: usize, rows: usize| {
            let (w, h) = (W / columns as f32, H / rows as f32);
            v2(w * ((i % columns) as f32 + 0.5), h * ((i / columns) as f32 + 0.5))
        };
        let of_slot = |slot: Slot, columns, rows, r: f32, pen: &mut Pen, stages: &mut _| {
            let stages: &mut BTreeMap<u8, Stage> = stages;
            for n in 0..slot.count() {
                let at = place(n as usize, columns, rows);
                let stage = stages.entry(n).or_default();
                let wearer = PlayerLook { face: n * 5 % 24, ..look(n as usize) };
                pen.at(at - v2(0.0, 12.0), 0.0, V2::ONE, |pen| {
                    sample(pen, Item(slot, n), wearer, r, stage, slot != Slot::Pop);
                });
                note(pen, at + v2(0.0, H / rows as f32 / 2.0 - 16.0), Item(slot, n).name());
            }
        };
        match sheet.as_str() {
            "hats" => of_slot(Slot::Hat, 9, 4, 92.0, pen, &mut stages),
            "faces" => of_slot(Slot::Face, 8, 3, 112.0, pen, &mut stages),
            "patterns" => of_slot(Slot::Pattern, 7, 2, 112.0, pen, &mut stages),
            "trails" => of_slot(Slot::Trail, 5, 3, 100.0, pen, &mut stages),
            "pops" => of_slot(Slot::Pop, 4, 3, 150.0, pen, &mut stages),
            "poses" => of_slot(Slot::Pose, 6, 2, 160.0, pen, &mut stages),
            "moods" => {
                for face in 0..24usize {
                    for mood in 0..6 {
                        let at = v2(70.0 + 155.0 * (face % 12) as f32, 60.0)
                            + v2((mood % 2) as f32 * 74.0, (mood / 2) as f32 * 88.0)
                            + v2(0.0, (face / 12) as f32 * 530.0);
                        let pose = Pose {
                            look: [v2(0.9, 0.0), v2(-0.5, -0.8), v2(0.0, 0.9)][mood % 3],
                            blink: mood == 2,
                            dead: mood == 3,
                            cheer: (mood == 4).then_some(0.3),
                            gun: (mood == 5).then_some(-0.3),
                            ..Default::default()
                        };
                        let look = PlayerLook { face: face as u8, ..look(face) };
                        blob(pen, at, 30.0, look, pose);
                    }
                }
            }
            "small" => {
                for i in 0..36 {
                    let look = PlayerLook { hat: i as u8, face: i as u8 * 7 % 24, ..look(i) };
                    let gun = Pose { gun: Some(-0.2), ..Default::default() };
                    blob(pen, place(i, 12, 7), 30.0, look, gun);
                    let look = PlayerLook {
                        pattern: i as u8 % 14,
                        color: (i / 5 + i) as u8 % 8,
                        hat: 0,
                        ..look
                    };
                    blob(pen, place(i + 48, 12, 7), 30.0, look, gun);
                }
            }
            "crowd" => {
                for i in 0..112 {
                    let n = i as u8;
                    let look = PlayerLook {
                        pattern: n % 14,
                        color: n / 14,
                        hat: (i * 11 % 36) as u8,
                        face: (i * 7 % 24) as u8,
                        ..Default::default()
                    };
                    blob(pen, place(i, 14, 8) + v2(0.0, 14.0), 34.0, look, Pose::default());
                }
            }
            "icons" => {
                for (i, c) in CARDS.iter().enumerate() {
                    let at = place(i, 15, 7);
                    let (paper, ink) = (rgb(c.color), rgb(INK));
                    pen.fill(Rect2::new(at - v2(60.0, 66.0), v2(120.0, 114.0)), paper);
                    glyph(pen, glyph_for(c.icon, c.name), at - v2(0.0, 9.0), 46.0, ink, paper);
                    pen.text_fit(c.name, at + v2(0.0, 60.0), 122.0, body(18.0, rgb(PAPER)));
                }
            }
            "chips" => {
                for (i, c) in CARDS.iter().enumerate() {
                    let at = place(i, 20, 10);
                    cards::chip(pen, c.id, at, 44.0, 1);
                    cards::chip(pen, c.id, at + v2(0.0, H / 2.0), 24.0, 1);
                }
            }
            "fronts" => {
                // With the back at the end.
                for (i, n) in (page * 10..CARDS.len() + 1).take(10).enumerate() {
                    pen.at(place(i, 5, 2), 0.0, V2::ONE, |pen| match CARDS.get(n) {
                        Some(c) => cards::front(pen, c.id, 0.0, i % 3),
                        None => cards::back(pen),
                    });
                }
            }
            "tiles" => {
                for (i, c) in CARDS.iter().skip(page * 20).take(20).enumerate() {
                    let r = Rect2::new(place(i, 4, 5) - v2(213.0, 101.0), v2(426.0, 202.0));
                    cards::tile(pen, c.id, r, i % 3, false);
                }
            }
            "rows" => {
                for (i, c) in CARDS.iter().skip(page * 36).take(36).enumerate() {
                    let r = Rect2::new(place(i, 4, 9) - v2(225.0, 55.0), v2(450.0, 110.0));
                    cards::row(pen, c.id, r, 1, 0.0);
                }
            }
            "lines" => {
                // As narrow as for catching up.
                for (i, c) in CARDS.iter().skip(page * 78).take(78).enumerate() {
                    let r = Rect2::new(place(i, 6, 13) - v2(138.0, 38.0), v2(276.0, 76.0));
                    cards::line(pen, c.id, r, false);
                }
            }
            "emotes" => {
                for i in 0..tags::EMOTES {
                    for (k, dy) in [(5.0, -200.0), (1.0, 200.0)] {
                        let mut b = Brush::zoomed(k);
                        tags::bubble(&mut b, &Xf::IDENTITY, i);
                        let at = place(i as usize, 8, 1) + v2(0.0, dy);
                        let k = if k > 1.0 { 3.0 } else { 1.0 };
                        pen.at(at, 0.0, v2(k, k), |pen| pen.mesh(&b));
                    }
                }
            }
            "symbols" => {
                for (i, name) in SYMBOLS.iter().enumerate() {
                    let at = place(i, 11, 5);
                    glyph(pen, name, at - v2(30.0, 20.0), 50.0, rgb(PAPER), rgb(0x7d7469));
                    glyph(pen, name, at + v2(52.0, 0.0), 14.0, rgb(YELLOW), rgb(INK));
                    note(pen, at + v2(0.0, 56.0), name);
                }
            }
            other => pen.text(other, v2(W, H) / 2.0, display(60.0, rgb(PAPER))),
        }
    });
}
