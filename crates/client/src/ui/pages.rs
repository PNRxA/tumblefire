//! Menu, customise, join, settings, connecting, disconnected and pause pages. Each is built once
//! and then shown or hidden.

use super::blob::{self, Pose, blob};
use super::cards;
use super::controls;
use super::couch::{badge, device_glyph, panel_rect};
use super::icons::glyph;
use super::kit::*;
use super::rules::Purpose;
use super::state::stacks;
use super::{Action, Ctx, Page, Shared, codex, data, howto, profile, range, wardrobe};
use super::{browser, lobby};
use crate::app::Remedy;
use crate::couch::{Device, SEATS};
use crate::settings::{normalize_code, normalize_server};
use godot::classes::control::{FocusMode, MouseFilter};
use godot::classes::{Control, LineEdit};
use godot::prelude::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use tumblefire_core::protocol::*;
use tumblefire_core::stats::Stats;

pub struct PageNode {
    pub root: Gd<Control>,
    /// Selected when the page opens.
    focus: Gd<Control>,
    /// Brings the controls up to date with the settings.
    pub refresh: Box<dyn FnMut()>,
}

impl PageNode {
    pub fn new<T: Inherits<Control>>(root: Gd<Control>, focus: &Gd<T>) -> Self {
        Self { root, focus: focus.clone().upcast(), refresh: Box::new(|| {}) }
    }
    pub fn opened(&mut self) {
        (self.refresh)();
        self.focus.grab_focus();
    }
}

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> BTreeMap<Page, PageNode> {
    let pages = [
        (Page::Menu, menu(ctx, root)),
        (Page::Customize, wardrobe::build(ctx, root)),
        (Page::Join, join(ctx, root)),
        (Page::Lobby, lobby::build(ctx, root)),
        (Page::Browser, browser::build(ctx, root)),
        (Page::Settings, settings(ctx, root)),
        (Page::Controls, controls::build(ctx, root)),
        (Page::Connecting, connecting(ctx, root)),
        (Page::Lost, lost(ctx, root)),
        (Page::Pause, pause(ctx, root)),
        (Page::CouchPause, couch_pause(ctx, root)),
        (Page::Codex, codex::build(ctx, root)),
        (Page::Profile, profile::build(ctx, root)),
        (Page::HowTo, howto::build(ctx, root)),
        (Page::Welcome, howto::invite(ctx, root)),
        (Page::Graduated, howto::graduated(ctx, root)),
        (Page::Range, range::build(ctx, root)),
        (Page::Data, data::build(ctx, root)),
    ];
    pages
        .into_iter()
        .map(|(p, mut node)| {
            node.root.set_visible(false);
            (p, node)
        })
        .collect()
}

/// A page that stops clicks from reaching what is behind it.
pub fn page(root: &Gd<Control>) -> Gd<Control> {
    let mut p = layer(root);
    p.set_mouse_filter(MouseFilter::STOP);
    p
}

/// Panel with a title tab, popping in when shown.
pub fn window(ctx: &Ctx, parent: &Gd<Control>, r: Rect2, title: &'static str) {
    window_with(ctx, parent, r, move |_| title);
}

/// A window whose title depends on what is going on.
pub fn window_with(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    title: impl Fn(&Shared) -> &'static str + 'static,
) {
    let c = ctx.clone();
    let color = rgb(ORANGE);
    sketch(ctx, parent, r, move |pen| {
        let r = Rect2::new(V2::ZERO, r.size);
        pen.panel(r, 36.0);
        let title = title(&c.shared.borrow());
        let style = display(46.0, rgb(CREAM)).outline(3.0).outline_color(rgb(INK).with_alpha(0.35));
        let w = pen.width(title, style) + 90.0;
        pen.at(v2(r.size.x / 2.0, 2.0), -0.012, V2::ONE, |pen| {
            pen.round(rect(-w / 2.0, -36.0, w, 80.0), 26.0, color.darkened(0.42));
            pen.round(rect(-w / 2.0, -42.0, w, 78.0), 26.0, color);
            pen.text(title, v2(0.0, -3.0), style);
        });
    });
}

fn label(ctx: &Ctx, parent: &Gd<Control>, at: V2, text: &'static str, style: Text) {
    sketch(ctx, parent, Rect2::new(at, V2::ONE), move |pen| pen.text(text, V2::ZERO, style));
}

// ---------------------------------------------------------------- backgrounds

/// The menu's animated scenery.
pub fn backdrop(ctx: &Ctx, root: &Gd<Control>) -> Gd<Control> {
    let mut c = sketch(ctx, root, rect(0.0, 0.0, W, H), scenery);
    // Nothing behind it should react to the mouse.
    c.set_mouse_filter(MouseFilter::STOP);
    c
}

const FLOOR: f32 = 1000.0;

pub fn scenery(pen: &mut Pen) {
    let t = time();
    pen.fill(rect(0.0, 0.0, W, H), rgb(0x33285a));
    let hub = v2(W / 2.0, 330.0);
    for i in 0..16 {
        let a = i as f32 / 16.0 * TAU + t * 0.035;
        let (l, r) = (V2::from_angle(a), V2::from_angle(a + TAU / 32.0));
        pen.poly(&[hub, hub + l * 1500.0, hub + r * 1500.0], rgb(0x3c3069));
    }
    for (r, a) in [(620.0, 0.05), (460.0, 0.06), (300.0, 0.07)] {
        pen.circle(hub, r + (t * 0.8 + r).sin() * 12.0, rgb(0xff8a5a).with_alpha(a));
    }
    // Hills
    for (k, y, amp, color) in [(0.0021, 850.0, 60.0, 0x2c2250u32), (0.0033, 930.0, 38.0, 0x251c44)]
    {
        let mut hill: Vec<V2> = (0..=48)
            .map(|i| {
                let x = i as f32 * 40.0;
                v2(x, y + (x * k + t * 0.06 + y).sin() * amp)
            })
            .collect();
        hill.extend([v2(W, H), v2(0.0, H)]);
        pen.poly(&hill, rgb(color));
    }
    pen.fill(rect(0.0, FLOOR, W, H - FLOOR), rgb(0x1b1433));
    pen.fill(rect(0.0, FLOOR, W, 6.0), rgb(0x5a4a94));

    // Blobs going about their business.
    for i in 0..9u32 {
        let r = 26.0 + 18.0 * hash(i * 7 + 1);
        let speed = (30.0 + 50.0 * hash(i * 7 + 2)) * if i % 2 == 0 { 1.0 } else { -1.0 };
        let span = W + 300.0;
        let x = (hash(i * 7 + 3) * span + t * speed).rem_euclid(span) - 150.0;
        let period = 0.9 + 0.5 * hash(i * 7 + 4);
        let phase = (t / period + hash(i * 7 + 5)).fract();
        let height = 4.0 * phase * (1.0 - phase);
        let y = FLOOR - r - height * (20.0 + 90.0 * hash(i * 7 + 6));
        // Flat at the moment of touching the ground, stretched in flight.
        let squash = 0.78 + 0.32 * smooth(height * 5.0) - 0.06 * smooth(height * 1.2);
        let shadow = 1.0 - 0.55 * height;
        pen.ellipse(v2(x, FLOOR + 14.0), v2(r * shadow, 7.0), rgb(INK).with_alpha(0.55));
        let look = PlayerLook {
            color: i as u8,
            face: (i * 7 % 24) as u8,
            hat: (i * 5 + 1) as u8 % look::HATS,
            pattern: i as u8,
            ..Default::default()
        };
        let pose = Pose {
            look: v2(speed.signum() * 0.8, 0.4 - height),
            squash,
            tilt: speed.signum() * (phase - 0.5) * 0.35,
            blink: (t * 0.31 + hash(i)).fract() < 0.035,
            ..Default::default()
        };
        blob(pen, v2(x, y + r * (1.0 - squash.sqrt())), r, look, pose);
    }
}

/// Darkens the game behind a page.
pub fn dim(ctx: &Ctx, root: &Gd<Control>) -> Gd<Control> {
    sketch(ctx, root, rect(0.0, 0.0, W, H), |pen| {
        pen.fill(rect(0.0, 0.0, W, H), rgb(0x120d20).with_alpha(0.72));
    })
}

/// The name of the game, centred on the origin.
fn logo(pen: &mut Pen, size: f32) {
    let word = "TUMBLEFIRE";
    let t = time();
    let style = display(size, Color::WHITE);
    let gap = size * 0.012;
    let widths: Vec<f32> = word.chars().map(|c| pen.width(&c.to_string(), style) + gap).collect();
    let total: f32 = widths.iter().sum();
    let mut x = -total / 2.0;
    let letters: Vec<(String, V2, f32, Color, Color)> = word
        .chars()
        .enumerate()
        .map(|(i, c)| {
            let center = x + widths[i] / 2.0;
            x += widths[i];
            let hot = i >= 6;
            // A hop runs through the word every few seconds.
            let wave = ((t * 0.9 - i as f32 * 0.09).rem_euclid(5.0) / 0.55).min(1.0);
            let hop = (wave * PI).sin() * size * 0.13;
            let tilt = if hot {
                0.0
            } else {
                (if i % 2 == 0 { -0.075 } else { 0.075 }) + (t * 1.3 + i as f32).sin() * 0.02
            };
            let drop = if hot { 0.0 } else { (i as f32 * 2.3).sin() * size * 0.045 };
            let colors = [0xffd23f, 0x7be36b, 0x35c2ff, 0xc77dff, 0xff7ac6, 0x2ee6c0];
            let (top, side) = if hot {
                (rgb([0xff7d3f, 0xff6b3a, 0xff5836, 0xff4632][i - 6]), rgb(0x9c1f2c))
            } else {
                let c = rgb(colors[i]);
                (c, c.darkened(0.45))
            };
            (c.to_string(), v2(center, drop - hop), tilt, top, side)
        })
        .collect();

    // Flames behind FIRE.
    let from = letters[6].1.x - size * 0.2;
    let to = letters[9].1.x;
    for (layer, color) in [(0u32, 0xb3263a), (1, 0xff5a2e), (2, 0xffb52e)] {
        for i in 0..9u32 {
            let k = i as f32 / 8.0;
            let id = i * 3 + layer;
            let flicker = (t * (3.0 + 2.0 * hash(id)) + hash(id + 50) * TAU).sin();
            let reach = 0.75 + 0.35 * hash(id + 99) + 0.1 * flicker;
            let h = size * (0.2 + (0.86 - 0.16 * layer as f32) * reach);
            let w = size * (0.21 - 0.04 * layer as f32);
            let base = v2(from + (to - from) * k, size * 0.32);
            // Two curves that meet in a swaying tip.
            let tip = v2(flicker * w * 0.7, -h);
            let side = |s: f32| {
                let bulge = v2(s * w * 1.25, -h * 0.42);
                move |u: f32| {
                    let v = 1.0 - u;
                    v2(s * w, 0.0) * (v * v) + bulge * (2.0 * u * v) + tip * (u * u)
                }
            };
            let (left, right) = (side(-1.0), side(1.0));
            let mut tongue: Vec<V2> = (0..=8).map(|j| base + left(j as f32 / 8.0)).collect();
            tongue.extend((0..8).rev().map(|j| base + right(j as f32 / 8.0)));
            pen.poly(&tongue, rgb(color));
        }
    }
    let edge = size * 0.075;
    for (c, at, tilt, _, _) in &letters {
        for dy in [size * 0.1, 0.0] {
            pen.at(*at + v2(0.0, dy), *tilt, V2::ONE, |pen| {
                pen.text(c, V2::ZERO, Text { color: rgb(INK), ..style }.outline(edge));
            });
        }
    }
    for (c, at, tilt, top, side) in &letters {
        for (dy, color) in [(0.07, *side), (0.035, *side), (0.0, *top)] {
            pen.at(*at + v2(0.0, size * dy), *tilt, V2::ONE, |pen| {
                pen.text(c, V2::ZERO, Text { color, ..style });
            });
        }
    }
}

// ---------------------------------------------------------------- menu

fn menu(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    sketch(ctx, &root, rect(W / 2.0, 205.0, 1.0, 1.0), |pen| logo(pen, 225.0));
    label(
        ctx,
        &root,
        v2(W / 2.0, 368.0),
        "Physics. Firearms. Poor decisions.",
        body(32.0, rgb(LILAC)),
    );

    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let icon_button = |r: Rect2, icon: &'static str, text: &'static str, color: u32, a: Action| {
        button_with(ctx, &root, r, color, act(a), move |pen, size| {
            let style = display(size.y * 0.4, rgb(CREAM));
            let style = style.outline(3.0).outline_color(rgb(INK).with_alpha(0.35));
            let s = size.y * 0.24;
            let w = pen.width(text, style).min(size.x - s * 4.5);
            let x = (size.x - w - s * 3.0) / 2.0;
            glyph(pen, icon, v2(x + s, size.y / 2.0), s, rgb(CREAM), rgb(color));
            pen.text_fit(text, v2(x + s * 3.0, size.y / 2.0), size.x - s * 4.5, style.left());
        })
    };
    let (x, w) = (230.0, 640.0);
    let quick = Action::PlayOnline(RoomSelector::Quick);
    let private = Action::Setup(Purpose::Create { public: false });
    let play = icon_button(rect(x, 432.0, w, 108.0), "bolt", "QUICK PLAY", ORANGE, quick);
    let half = (w - 24.0) / 2.0;
    let next = x + half + 24.0;
    let browse = Action::Open(Page::Browser);
    let open = |p| Action::Open(p);
    let green = 0x3fa655;
    let violet = 0x9a5fe0;
    let purple = 0x6a5aa8;
    let offline = Action::Setup(Purpose::Offline);
    let rows = [
        [("eye", "FIND A ROOM", BLUE, browse), ("people", "JOIN CODE", BLUE, open(Page::Join))],
        [("crown", "NEW ROOM", BLUE, private), ("gun", "PLAY OFFLINE", green, offline)],
        [
            ("crate", "WORKSHOP", violet, open(Page::Workshop)),
            ("target", "PRACTICE", green, Action::Practice),
        ],
        [
            ("cards", "CODEX", violet, open(Page::Codex)),
            ("star", "LEARN", violet, open(Page::HowTo)),
        ],
        [
            ("saw", "SETTINGS", purple, open(Page::Settings)),
            ("cross", "QUIT", purple, Action::Quit),
        ],
    ];
    for (i, row) in rows.into_iter().enumerate() {
        for ((icon, text, color, action), x) in row.into_iter().zip([x, next]) {
            icon_button(rect(x, 560.0 + i as f32 * 87.0, half, 73.0), icon, text, color, action);
        }
    }

    // Whoever is selected below
    let card = rect(1090.0, 430.0, 620.0, 310.0);
    let c = ctx.clone();
    sketch(ctx, &root, card, move |pen| {
        let size = card.size;
        pen.panel(Rect2::new(V2::ZERO, size), 36.0);
        let s = c.shared.borrow();
        let look = s.settings.profiles[s.selected].look;
        pedestal(pen, v2(150.0, 222.0), 72.0, look);
        let title = if s.couch() { format!("PLAYER {}", s.selected + 1) } else { "YOU".into() };
        pen.text(&title, v2(290.0, 56.0), display(30.0, rgb(YELLOW)).left());
    });
    let x = card.position.x + 286.0;
    let name = name_field(ctx, &root, rect(x, 510.0, 298.0, 60.0));
    let a = act(Action::Open(Page::Customize));
    button(ctx, &root, rect(x, 588.0, 298.0, 58.0), "CUSTOMISE", 0x9a5fe0, a);
    let a = act(Action::Open(Page::Profile));
    button(ctx, &root, rect(x, 662.0, 298.0, 54.0), "PROFILE", 0x6a5aa8, a);
    strip(ctx, &root, rect(1090.0, 772.0, 620.0, 146.0));

    let c = ctx.clone();
    sketch(ctx, &root, rect(W / 2.0, 1052.0, 1.0, 1.0), move |pen| {
        let server = c.shared.borrow().settings.server.clone();
        let line = format!("v{}   |   server: {server}", env!("CARGO_PKG_VERSION"));
        pen.text(&line, V2::ZERO, body(20.0, rgb(GREY)));
    });
    let mut node = PageNode::new(root, &play);
    node.refresh = sync_name(ctx, name);
    node
}

/// The people on this couch, and the places that are still free.
fn strip(ctx: &Ctx, root: &Gd<Control>, r: Rect2) {
    let gap = 14.0;
    let w = (r.size.x - gap * (SEATS - 1) as f32) / SEATS as f32;
    for slot in 0..SEATS {
        let tile = rect(r.position.x + slot as f32 * (w + gap), r.position.y, w, r.size.y);
        let c = ctx.clone();
        let b = bare_button(ctx, root, tile, ("ui_hover", "ui_click"), move || {
            c.act(Action::Seat(slot))
        });
        let (me, c) = (b.clone(), ctx.clone());
        let mut hover = 0.0;
        drawn(ctx, &b, move |pen| {
            let s = c.shared.borrow();
            let hot = me.is_hovered() || focused(&me);
            ease_to(&mut hover, hot as u8 as f32, 18.0);
            let all = Rect2::new(V2::ZERO, tile.size);
            let mid = tile.size.x / 2.0;
            if focused(&me) {
                pen.round_line(all.grow(6.0), 30.0, 5.0, rgb(YELLOW));
            }
            let Some(seat) = s.seats.iter().find(|x| x.slot == slot) else {
                // Only the next one says how it works.
                let next = (0..SEATS).find(|i| s.seats.iter().all(|x| x.slot != *i));
                let fill = mix(rgb(INK), rgb(PANEL), 0.4 + 0.6 * hover);
                pen.boxed(all, 24.0, Some(fill), Some((3.0, rgb(PANEL_HI))), None);
                let bright = rgb(if next == Some(slot) { CREAM } else { GREY });
                glyph(pen, "plus", v2(mid, 44.0), 17.0, bright, rgb(INK));
                if next == Some(slot) {
                    pen.text("PRESS A", v2(mid, 88.0), display(21.0, rgb(CREAM)));
                    pen.text("to join in", v2(mid, 114.0), body(19.0, rgb(LILAC)));
                }
                return;
            };
            let profile = &s.settings.profiles[slot];
            let color = blob::player_color(profile.look);
            let chosen = s.selected == slot && s.couch();
            let fill = mix(rgb(PANEL), color, 0.12 + 0.1 * hover + 0.14 * chosen as u8 as f32);
            let border = if chosen { (5.0, rgb(CREAM)) } else { (3.0, color) };
            pen.boxed(all, 24.0, Some(fill), Some(border), None);
            let hop = (time() * 3.0 + slot as f32).sin().abs();
            let pose = Pose { squash: 0.94 + 0.08 * hop, ..Default::default() };
            blob(pen, v2(mid, 66.0 - hop * 5.0), 27.0, profile.look, pose);
            badge(pen, v2(24.0, 20.0), slot, color, 18.0);
            let ink = rgb(if seat.lost.is_some() { RED } else { LILAC });
            device_glyph(pen, v2(tile.size.x - 25.0, 20.0), 9.5, seat.device, ink);
            let style = display(19.0, rgb(CREAM));
            pen.text_fit(&profile.name, v2(mid, 109.0), tile.size.x - 16.0, style);
            let hint = match seat.device {
                _ if seat.leaving > 0.0 => "leaving...",
                _ if seat.lost.is_some() => "not connected",
                Device::Pad(_) if s.couch() => "Y: new look",
                Device::Pad(_) => "gamepad",
                Device::Keyboard => "keyboard",
            };
            pen.text(hint, v2(mid, 130.0), body(15.0, rgb(LILAC)));
        });
        // For those who have no button to hold.
        let c = ctx.clone();
        let at = rect(tile.end().x - 26.0, tile.position.y - 14.0, 40.0, 40.0);
        let mut out = bare_button(ctx, root, at, ("ui_hover", "ui_back"), move || {
            c.act(Action::DropOut(slot))
        });
        out.set_focus_mode(FocusMode::NONE);
        out.set_visible(false);
        let me = out.clone();
        drawn(ctx, &out, move |pen| {
            let color = if me.is_hovered() { rgb(RED) } else { rgb(PANEL_HI) };
            pen.circle(v2(20.0, 20.0), 18.0, rgb(INK));
            pen.circle(v2(20.0, 20.0), 15.0, color);
            glyph(pen, "cross", v2(20.0, 20.0), 8.0, rgb(CREAM), color);
        });
        let c = ctx.clone();
        sketch(ctx, root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
            let s = c.shared.borrow();
            let keyboard = |x: &super::SeatView| x.slot == slot && x.device == Device::Keyboard;
            let show = s.couch() && s.seats.iter().any(keyboard);
            drop(s);
            if out.is_visible() != show {
                out.set_visible(show);
            }
        });
    }
}

/// The player's blob, bouncing in place on a little stage at `ground`.
pub fn pedestal(pen: &mut Pen, ground: V2, r: f32, look: PlayerLook) {
    let t = time();
    let phase = (t * 0.75).fract();
    let height = 4.0 * phase * (1.0 - phase);
    let squash = 0.86 + 0.18 * smooth(height * 4.0) - 0.03 * height;
    for i in 0..10 {
        let a = i as f32 / 10.0 * TAU + t * 0.1;
        let hub = ground - v2(0.0, r);
        let (l, rr) = (V2::from_angle(a), V2::from_angle(a + TAU / 20.0));
        let reach = r * 1.58;
        pen.poly(&[hub, hub + l * reach, hub + rr * reach], rgb(PANEL_HI).with_alpha(0.45));
    }
    pen.ellipse(ground + v2(0.0, 26.0), v2(r * 1.55, r * 0.34), rgb(INK));
    pen.ellipse(
        ground + v2(0.0, 14.0),
        v2(r * 1.55, r * 0.34),
        blob::player_color(look).darkened(0.45),
    );
    pen.ellipse(
        ground + v2(0.0, 6.0),
        v2(r * 1.42, r * 0.28),
        blob::player_color(look).darkened(0.2),
    );
    let shadow = 0.95 - 0.35 * height;
    pen.ellipse(ground + v2(0.0, 6.0), v2(r * shadow, r * 0.18 * shadow), rgb(INK).with_alpha(0.5));
    let gaze = v2((t * 0.7).sin() * 0.7, (t * 0.43).cos() * 0.25);
    let pose = Pose {
        look: gaze,
        squash,
        tilt: (t * 0.9).sin() * 0.05,
        blink: (t * 0.27).fract() < 0.03,
        ..Default::default()
    };
    let y = ground.y - r * squash.sqrt() - height * r * 0.3;
    blob(pen, v2(ground.x, y), r, look, pose);
}

pub fn name_field(ctx: &Ctx, root: &Gd<Control>, r: Rect2) -> Gd<LineEdit> {
    let initial = ctx.shared.borrow().settings.profiles[0].name.clone();
    let mut e = line_edit(root, r, &initial, MAX_NAME_CHARS, 32);
    e.set_placeholder("Your name");
    let c = ctx.clone();
    e.signals().text_changed().connect(move |text: GString| {
        let mut s = c.shared.borrow_mut();
        let slot = s.selected;
        s.settings.profiles[slot].name = text.to_string();
        drop(s);
        c.act(Action::ProfileChanged);
    });
    let mut me = e.clone();
    e.signals().text_submitted().connect(move |_: GString| me.release_focus());
    e
}

pub fn sync_name(ctx: &Ctx, mut field: Gd<LineEdit>) -> Box<dyn FnMut()> {
    let c = ctx.clone();
    Box::new(move || {
        let s = c.shared.borrow();
        let name = s.settings.profiles[s.selected].name.clone();
        drop(s);
        field.set_text(&name);
    })
}

fn look_of(s: &Shared) -> PlayerLook {
    s.settings.profiles[s.selected].look
}
// ---------------------------------------------------------------- join

fn join(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(560.0, 270.0, 800.0, 520.0);
    // Also where one ends up after entering a code that does not exist.
    let wrong = |s: &Shared| matches!(s.remedy, Remedy::EnterCode(_));
    window_with(ctx, &root, frame, move |s| if wrong(s) { "COULDN'T JOIN" } else { "JOIN A ROOM" });
    let c = ctx.clone();
    sketch(ctx, &root, rect(W / 2.0, 368.0, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        if wrong(&s) {
            pen.paragraph(&s.reason, v2(0.0, -4.0), 640.0, body(28.0, rgb(0xff8f8f)));
        } else {
            let hint = "Ask a friend for the code on their screen";
            pen.text(hint, V2::ZERO, body(28.0, rgb(LILAC)));
        }
    });
    let code = line_edit(&root, rect(710.0, 408.0, 500.0, 140.0), "", ROOM_CODE_LEN, 96);
    let mut me = code.clone();
    code.signals().text_changed().connect(move |text: GString| {
        let text = text.to_string();
        let fixed = normalize_code(&text);
        if fixed != text {
            me.set_text(&fixed);
            me.set_caret_column(fixed.len() as i32);
        }
    });
    let submit = |c: Ctx, field: Gd<LineEdit>, watch: bool| {
        move || {
            let code = normalize_code(&field.get_text().to_string());
            if code.len() == ROOM_CODE_LEN {
                let room = RoomSelector::Code(code);
                c.act(if watch { Action::Watch(room) } else { Action::PlayOnline(room) });
            }
        }
    };
    let go = submit(ctx.clone(), code.clone(), false);
    code.signals().text_submitted().connect(move |_: GString| go());
    let r = rect(840.0, 640.0, 270.0, 96.0);
    button(ctx, &root, r, "JOIN", 0x3fa655, submit(ctx.clone(), code.clone(), false));
    let r = rect(1130.0, 640.0, 190.0, 96.0);
    button(ctx, &root, r, "WATCH", 0x6a5aa8, submit(ctx.clone(), code.clone(), true));
    let c = ctx.clone();
    button(ctx, &root, rect(600.0, 640.0, 220.0, 96.0), "BACK", GREY, move || c.act(Action::Back));
    let c = ctx.clone();
    sketch(ctx, &root, rect(W / 2.0, 592.0, 1.0, 1.0), move |pen| {
        let line = format!("on {}", c.shared.borrow().server);
        pen.text_fit(&line, V2::ZERO, 700.0, body(22.0, rgb(GREY)));
    });
    let mut field = code.clone();
    let mut node = PageNode::new(root, &code);
    let c = ctx.clone();
    // Selected as soon as the field gets the focus, so that typing replaces it.
    node.refresh = Box::new(move || match &c.shared.borrow().remedy {
        Remedy::EnterCode(code) => field.set_text(code),
        _ => field.set_text(""),
    });
    node
}

// ---------------------------------------------------------------- settings

fn settings(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(170.0, 120.0, 1580.0, 850.0);
    window(ctx, &root, frame, "SETTINGS");
    let head = display(34.0, rgb(YELLOW)).left();
    let text = body(28.0, rgb(CREAM)).left();
    let s = ctx.shared.borrow().settings.clone();

    let (x, field) = (240.0, 470.0);
    label(ctx, &root, v2(x, 222.0), "SOUND", head);
    type Get = fn(&mut crate::settings::Settings) -> &mut f32;
    let sliders: [(&'static str, f32, u32, Get); 5] = [
        ("Everything", 280.0, ORANGE, |s| &mut s.master),
        ("Music", 338.0, BLUE, |s| &mut s.music),
        ("Effects", 396.0, BLUE, |s| &mut s.sfx),
        ("Announcer", 454.0, BLUE, |s| &mut s.voice),
        ("Screen shake", 594.0, GREEN, |s| &mut s.shake),
    ];
    let mut first = None;
    for (name, y, color, get) in sliders {
        label(ctx, &root, v2(x, y), name, text);
        let c = ctx.clone();
        let initial = *get(&mut s.clone());
        let node =
            slider(ctx, &root, rect(field, y - 24.0, 340.0, 48.0), initial, color, move |v| {
                *get(&mut c.shared.borrow_mut().settings) = v;
                c.act(Action::SettingsChanged);
            });
        let c = ctx.clone();
        sketch(ctx, &root, rect(field + 420.0, y, 1.0, 1.0), move |pen| {
            let v = *get(&mut c.shared.borrow().settings.clone());
            pen.text(&format!("{:.0}%", v * 100.0), V2::ZERO, display(26.0, rgb(LILAC)).right());
        });
        first.get_or_insert(node);
    }
    label(ctx, &root, v2(x, 536.0), "SCREEN", head);
    type Flag = fn(&mut crate::settings::Settings) -> &mut bool;
    let toggles: [(&'static str, f32, Flag); 3] = [
        ("Fullscreen", 652.0, |s| &mut s.fullscreen),
        ("V-sync", 712.0, |s| &mut s.vsync),
        ("Instant controls", 772.0, |s| &mut s.prediction),
    ];
    for (name, y, get) in toggles {
        label(ctx, &root, v2(x, y), name, text);
        let c = ctx.clone();
        let initial = *get(&mut s.clone());
        toggle(ctx, &root, rect(field, y - 22.0, 104.0, 44.0), initial, move |v| {
            *get(&mut c.shared.borrow_mut().settings) = v;
            c.act(Action::SettingsChanged);
        });
    }

    let x = 990.0;
    label(ctx, &root, v2(x, 222.0), "SERVER", head);
    let server = line_edit(&root, rect(x, 250.0, 690.0, 62.0), &s.server, 200, 28);
    let commit = |c: Ctx, mut e: Gd<LineEdit>| {
        move || {
            let address = normalize_server(&e.get_text().to_string());
            e.set_text(&address);
            c.shared.borrow_mut().settings.server = address;
            c.act(Action::SettingsChanged);
        }
    };
    let done = commit(ctx.clone(), server.clone());
    server.signals().focus_exited().connect(done);
    let mut done = commit(ctx.clone(), server.clone());
    server.signals().text_submitted().connect(move |_: GString| done());

    label(ctx, &root, v2(x, 372.0), "CONTROLS", head);
    let c = ctx.clone();
    sketch(ctx, &root, rect(x, 400.0, 690.0, 340.0), move |pen| {
        let rows = controls::overview(&c.shared.borrow().settings.controls);
        let h = 37.0;
        for (i, (what, keys, pad)) in rows.iter().enumerate() {
            let y = i as f32 * h;
            if i % 2 == 0 {
                pen.round(rect(-14.0, y, 718.0, h), 12.0, rgb(NIGHT));
            }
            let (y, bright) = (y + h / 2.0, body(22.0, rgb(CREAM)).left());
            pen.text(what, v2(4.0, y), body(22.0, rgb(LILAC)).left());
            pen.text_fit(keys, v2(232.0, y), 232.0, bright);
            pen.text_fit(pad, v2(474.0, y), 222.0, bright);
        }
    });
    let c = ctx.clone();
    let r = rect(x, 754.0, 690.0, 72.0);
    button(ctx, &root, r, "CHANGE CONTROLS", 0x6a5aa8, move || c.act(Action::Open(Page::Controls)));
    let c = ctx.clone();
    let r = rect(x, 858.0, 334.0, 76.0);
    button(ctx, &root, r, "STATS FILE", 0x6a5aa8, move || c.act(Action::Open(Page::Data)));
    let c = ctx.clone();
    let r = rect(x + 356.0, 858.0, 334.0, 76.0);
    button(ctx, &root, r, "DONE", 0x3fa655, move || c.act(Action::Back));
    PageNode::new(root, first.as_ref().expect("there are sliders"))
}

// ---------------------------------------------------------------- connecting, disconnected

fn connecting(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let c = ctx.clone();
    let frame = rect(560.0, 300.0, 800.0, 420.0);
    sketch(ctx, &root, frame, move |pen| {
        pen.panel(Rect2::new(V2::ZERO, frame.size), 36.0);
        let s = c.shared.borrow();
        let dots = ".".repeat(1 + (time() * 2.5) as usize % 3);
        let title = if s.reconnecting { "RECONNECTING" } else { "CONNECTING" };
        let style = display(56.0, rgb(CREAM));
        let w = pen.width(title, style);
        let x = frame.size.x / 2.0;
        pen.text(title, v2(x, 206.0), style);
        pen.text(&dots, v2(x + w / 2.0 + 4.0, 206.0), style.left());
        pen.text_fit(&s.target, v2(x, 258.0), 700.0, body(26.0, rgb(LILAC)));
        for i in 0..5 {
            let hop = (time() * 5.0 - i as f32 * 0.6).sin().max(0.0);
            let look = PlayerLook { color: i, face: i, ..Default::default() };
            let at = v2(x + (i as f32 - 2.0) * 72.0, 122.0 - hop * 36.0);
            blob(pen, at, 25.0, look, Pose { squash: 0.92 + 0.12 * hop, ..Default::default() });
        }
    });
    let c = ctx.clone();
    let r = rect(W / 2.0 - 140.0, 610.0, 280.0, 76.0);
    let b = button(ctx, &root, r, "CANCEL", GREY, move || c.act(Action::Leave));
    PageNode::new(root, &b)
}

/// That room is not to be had.
fn other_rooms(s: &Shared) -> bool {
    matches!(s.remedy, Remedy::QuickPlay | Remedy::Banned)
}

fn lost(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(480.0, 250.0, 960.0, 560.0);
    window_with(ctx, &root, frame, |s| match s.remedy {
        Remedy::Banned => "REMOVED",
        _ if s.dropped => "DISCONNECTED",
        _ => "COULDN'T JOIN",
    });
    let c = ctx.clone();
    sketch(ctx, &root, frame, move |pen| {
        let s = c.shared.borrow();
        let x = frame.size.x / 2.0;
        let sway = (time() * 1.6).sin();
        pen.ellipse(v2(x, 236.0), v2(78.0, 14.0), rgb(INK).with_alpha(0.6));
        let look = PlayerLook { hat: 0, ..look_of(&s) };
        let pose = Pose { dead: true, squash: 0.86 + 0.02 * sway, ..Default::default() };
        blob(pen, v2(x, 172.0), 70.0, look, pose);
        for i in 0..3 {
            let a = time() * 2.0 + i as f32 * TAU / 3.0;
            let at = v2(x, 92.0) + V2::from_angle(a) * v2(72.0, 16.0);
            super::icons::star(pen, at, 13.0, rgb(YELLOW));
        }
        pen.paragraph(&s.reason, v2(x, 322.0), 800.0, body(32.0, rgb(CREAM)));
    });
    let c = ctx.clone();
    let r = rect(940.0, 680.0, 420.0, 90.0);
    let act = move || {
        let quick = other_rooms(&c.shared.borrow());
        c.act(if quick { Action::PlayOnline(RoomSelector::Quick) } else { Action::Retry });
    };
    let c = ctx.clone();
    let retry = button_with(ctx, &root, r, ORANGE, act, move |pen, size| {
        let quick = other_rooms(&c.shared.borrow());
        let label = if quick { "QUICK PLAY" } else { "TRY AGAIN" };
        let style = display(size.y * 0.42, rgb(CREAM));
        let style = style.outline(3.0).outline_color(rgb(INK).with_alpha(0.35));
        pen.text_fit(label, size / 2.0, size.x - 40.0, style);
    });
    let c = ctx.clone();
    button(ctx, &root, rect(560.0, 680.0, 350.0, 90.0), "MAIN MENU", GREY, move || {
        c.act(Action::Leave)
    });
    PageNode::new(root, &retry)
}

// ---------------------------------------------------------------- pause

fn pause(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let left = rect(200.0, 170.0, 540.0, 740.0);
    window(ctx, &root, left, "PAUSED");
    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let x = left.position.x + 50.0;
    let w = left.size.x - 100.0;
    let resume = button(ctx, &root, rect(x, 260.0, w, 100.0), "RESUME", ORANGE, act(Action::Back));
    let c = ctx.clone();
    let setup = act(Action::Setup(Purpose::Live));
    button_with(ctx, &root, rect(x, 384.0, w, 92.0), 0x3fa655, setup, move |pen, size| {
        let s = c.shared.borrow();
        let Some(hud) = &s.hud else { return };
        let host = hud.hosting().is_some();
        let title = if host { "RULES AND BOTS" } else { "RULES AND PLAYERS" };
        let style = display(35.0, rgb(CREAM)).outline(3.0);
        let style = style.outline_color(rgb(INK).with_alpha(0.35));
        pen.text_fit(title, v2(size.x / 2.0, 34.0), size.x - 30.0, style);
        let line = format!(
            "{}, {} playing",
            super::rules::mode_name(hud.settings.mode),
            hud.players().count()
        );
        pen.text_fit(&line, v2(size.x / 2.0, 66.0), size.x - 30.0, body(20.0, rgb(CREAM)));
    });
    let open = act(Action::Open(Page::Settings));
    let half = (w - 16.0) / 2.0;
    button(ctx, &root, rect(x, 742.0, half, 60.0), "SETTINGS", 0x6a5aa8, open);
    let open = act(Action::Open(Page::Codex));
    button(ctx, &root, rect(x + half + 16.0, 742.0, half, 60.0), "CODEX", 0x6a5aa8, open);
    button(ctx, &root, rect(x, 822.0, w, 60.0), "LEAVE GAME", RED, act(Action::Leave));

    // Room code
    let c = ctx.clone();
    let copied = Rc::new(Cell::new(-10.0f32));
    let stamp = copied.clone();
    let mut invite = button_with(
        ctx,
        &root,
        rect(x, 506.0, w, 100.0),
        PANEL_HI,
        move || {
            stamp.set(time());
            c.act(Action::CopyCode);
        },
        {
            let c = ctx.clone();
            move |pen, size| {
                let s = c.shared.borrow();
                let Some(hud) = &s.hud else { return };
                if s.offline {
                    pen.text("Offline game", size / 2.0, display(32.0, rgb(LILAC)));
                    return;
                }
                let fresh = time() - copied.get() < 1.6;
                let hint = if fresh { "Copied!" } else { "Click to copy, send to friends" };
                let color = rgb(if fresh { 0x8fe57f } else { LILAC });
                pen.text(hint, v2(size.x / 2.0, 77.0), body(21.0, color));
                let code = format!("ROOM {}", hud.room.code);
                pen.text(&code, v2(size.x / 2.0, 40.0), display(44.0, rgb(YELLOW)));
            }
        },
    );
    invite.set_focus_mode(FocusMode::ALL);

    // What concerns whoever has opened this
    let half = (w - 16.0) / 2.0;
    let r = rect(x, 640.0, half, 80.0);
    let watch = own_button(ctx, &root, r, watch_action, watch_label);
    let r = rect(x + half + 16.0, 640.0, half, 80.0);
    let team = own_button(ctx, &root, r, team_action, team_label);
    let c = ctx.clone();
    let own = [(watch, watch_label as fn(&Shared) -> _), (team, team_label)];
    sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        let on = own.each_ref().map(|(_, label)| label(&c.shared.borrow()).is_some());
        for ((b, _), on) in own.iter().zip(on) {
            if b.is_disabled() == on {
                b.clone().set_disabled(!on);
            }
        }
    });

    let right = rect(790.0, 170.0, 930.0, 740.0);
    window(ctx, &root, right, "YOUR BUILD");
    let c = ctx.clone();
    sketch(ctx, &root, right, move |pen| {
        let s = c.shared.borrow();
        let Some(me) = s.hud.as_ref().and_then(|h| h.me(s.owner)) else { return };
        let mutators = s.hud.as_ref().map_or(Mutators::empty(), |h| h.setup.mutators);
        build_view(pen, Rect2::new(V2::ZERO, right.size), &me.cards, mutators);
    });
    PageNode::new(root, &resume)
}

/// Icon, text, and the team it is about.
type Label = (&'static str, String, Option<u8>);

/// Whoever has the page open.
fn myself(s: &Shared) -> Option<(usize, &RosterEntry)> {
    let hud = s.hud.as_ref()?;
    let slot = s.owner.or(hud.locals.first().map(|l| l.slot))?;
    Some((slot, hud.me(Some(slot))?))
}
/// To watch, or to play again; and what the button says, unless there is nothing to press.
fn watch_action(s: &Shared) -> Option<Action> {
    let (slot, me) = myself(s)?;
    let local = s.hud.as_ref()?.local(slot)?;
    let watch = !local.changing.unwrap_or(me.spectator);
    Some(Action::Send(Some(slot), ClientMsg::SetSpectating(watch)))
}
fn watch_label(s: &Shared) -> Option<Label> {
    let (slot, me) = myself(s)?;
    let local = s.hud.as_ref()?.local(slot)?;
    Some(match (local.changing, me.spectator) {
        (Some(true), _) => ("eye", "KEEP PLAYING".into(), None),
        (Some(false), _) => ("eye", "KEEP WATCHING".into(), None),
        (None, true) => ("gun", "PLAY".into(), None),
        (None, false) => ("eye", "JUST WATCH".into(), None),
    })
}
fn team_action(s: &Shared) -> Option<Action> {
    let (slot, me) = myself(s)?;
    let hud = s.hud.as_ref().filter(|h| h.may_change_team())?;
    let team = (me.team? + 1) % hud.settings.teams;
    Some(Action::Send(Some(slot), ClientMsg::SetTeam { team }))
}
fn team_label(s: &Shared) -> Option<Label> {
    let team = myself(s)?.1.team?;
    team_action(s).map(|_| ("swap", super::teams::team_title(team), Some(team)))
}

/// A button about one player, whose label depends on how things are.
fn own_button(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    action: fn(&Shared) -> Option<Action>,
    label: fn(&Shared) -> Option<Label>,
) -> Gd<godot::classes::Button> {
    let c = ctx.clone();
    let act = move || {
        let action = action(&c.shared.borrow());
        if let Some(a) = action {
            c.act(a);
        }
    };
    let c = ctx.clone();
    button_with(ctx, parent, r, 0x6a5aa8, act, move |pen, size| {
        let s = c.shared.borrow();
        let y = size.y / 2.0;
        let style = display((size.y * 0.32).min(24.0), rgb(CREAM)).left();
        let Some((icon, text, team)) = label(&s) else {
            // Only the team can be missing.
            let teams = s.hud.as_ref().is_some_and(|h| h.settings.teams > 0);
            let text = if teams { "Teams: between rounds" } else { "No teams" };
            pen.text_fit(text, size / 2.0, size.x - 20.0, body(19.0, rgb(NIGHT)));
            return;
        };
        match team {
            Some(t) => super::teams::emblem(pen, v2(30.0, y), 13.0, t),
            None => glyph(pen, icon, v2(30.0, y), 13.0, rgb(CREAM), rgb(0x6a5aa8)),
        }
        pen.text_fit(&text, v2(54.0, y), size.x - 64.0, style);
    })
}

/// For one of several local players: at their place on the screen, so that the others can go on.
fn couch_pause(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = layer(root);
    let r = rect(0.0, 402.0, panel_rect(0).size.x, 580.0);
    let mut back = Control::new_alloc();
    back.set_mouse_filter(MouseFilter::STOP);
    place(&root, &back, r);
    let c = ctx.clone();
    drawn(ctx, &back, move |pen| {
        let s = c.shared.borrow();
        let Some(slot) = s.owner else { return };
        let me = s.hud.as_ref().and_then(|h| h.local(slot).and_then(|l| h.roster.get(&l.id)));
        let profile = &s.settings.profiles[slot];
        let (name, look) = me.map_or((&profile.name, profile.look), |r| (&r.name, r.look));
        let color = blob::player_color(look);
        let all = Rect2::new(V2::ZERO, r.size);
        let shade = Some((16.0, v2(0.0, 8.0), Color::BLACK.with_alpha(0.3)));
        pen.boxed(all, 28.0, Some(rgb(PANEL).with_alpha(0.96)), Some((5.0, color)), shade);
        badge(pen, v2(38.0, 36.0), slot, color, 24.0);
        pen.text_fit(name, v2(74.0, 36.0), r.size.x - 92.0, display(27.0, rgb(CREAM)).left());
    });
    let (x, w) = (20.0, r.size.x - 40.0);
    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let at = |i: usize| rect(x, r.position.y + 72.0 + i as f32 * 72.0, w, 56.0);
    let resume = button(ctx, &root, at(0), "RESUME", ORANGE, act(Action::Back));
    let purple = 0x6a5aa8;
    button(ctx, &root, at(1), "ROOM AND BUILD", purple, act(Action::Open(Page::Pause)));
    button(ctx, &root, at(2), "SETTINGS", purple, act(Action::Open(Page::Settings)));
    let c = ctx.clone();
    own_button(ctx, &root, at(3), watch_action, watch_label);
    own_button(ctx, &root, at(4), team_action, team_label);
    button(ctx, &root, at(5), "DROP OUT", purple, move || {
        let owner = c.shared.borrow().owner;
        if let Some(slot) = owner {
            c.act(Action::DropOut(slot));
        }
    });
    button(ctx, &root, at(6), "END GAME FOR ALL", RED, act(Action::Leave));
    let mut node = PageNode::new(root.clone(), &resume);
    let (c, mut root) = (ctx.clone(), root);
    node.refresh = Box::new(move || {
        let slot = c.shared.borrow().owner.unwrap_or(0);
        root.set_position(v2(super::couch::menu_x(c.shared.borrow().hud.as_ref(), slot), 0.0));
    });
    node
}

/// All owned cards, and what they add up to.
fn build_view(
    pen: &mut Pen,
    r: Rect2,
    owned: &[tumblefire_core::cards::CardId],
    mutators: Mutators,
) {
    let owned_stacks = stacks(owned);
    if owned.is_empty() {
        let mid = r.center() - v2(0.0, 60.0);
        glyph(pen, "cards", mid - v2(0.0, 80.0), 60.0, rgb(PANEL_HI), rgb(PANEL));
        pen.text("No cards yet", mid + v2(0.0, 20.0), display(38.0, rgb(LILAC)));
        let hint = "Losing a round has its upsides: losers pick a card.";
        pen.text(hint, mid + v2(0.0, 66.0), body(24.0, rgb(GREY)));
    }
    // Up to ten cards in detail; beyond that, icons and names.
    let detailed = owned_stacks.len() <= 10;
    let (columns, gap) = if detailed { (2, 18.0) } else { (4, 12.0) };
    let w = (r.size.x - 80.0 - gap * (columns - 1) as f32) / columns as f32;
    let rows = owned_stacks.len().div_ceil(columns);
    let h =
        ((r.size.y - 230.0) / rows.max(1) as f32 - gap).min(if detailed { 104.0 } else { 72.0 });
    for (i, &(id, n)) in owned_stacks.iter().enumerate() {
        let x = 40.0 + (i % columns) as f32 * (w + gap);
        let y = 74.0 + (i / columns) as f32 * (h + gap);
        if detailed {
            cards::row(pen, id, rect(x, y, w, h), n, 0.0);
            continue;
        }
        let size = h.min(56.0);
        cards::chip(pen, id, v2(x + size / 2.0, y + h / 2.0), size, n);
        let style = display((h * 0.34).min(21.0), rgb(CREAM)).left();
        let room = w - size - 14.0;
        let lines = pen.wrap(cards::card_name(id), room, style);
        let top = y + h / 2.0 - (lines.len() - 1) as f32 * style.size * 0.6;
        for (j, line) in lines.iter().enumerate() {
            let at = v2(x + size + 12.0, top + j as f32 * style.size * 1.2);
            pen.text_fit(line, at, room, style);
        }
    }
    let s = Stats::for_player(owned, mutators);
    let base = Stats::default();
    let facts = [
        ("HEALTH", s.max_hp, base.max_hp, 0, true),
        ("DAMAGE", s.damage * s.pellets as f32, base.damage * base.pellets as f32, 0, true),
        ("SHOTS", s.magazine as f32, base.magazine as f32, 0, true),
        ("RELOAD", s.reload_time, base.reload_time, 1, false),
        ("SPEED", s.speed, base.speed, 0, true),
        ("PULSE", s.pulse_cooldown, base.pulse_cooldown, 1, false),
    ];
    let bar = rect(40.0, r.size.y - 124.0, r.size.x - 80.0, 92.0);
    pen.round(bar, 22.0, rgb(NIGHT));
    let step = bar.size.x / facts.len() as f32;
    for (i, (name, value, base, decimals, more_is_better)) in facts.into_iter().enumerate() {
        let x = bar.position.x + step * (i as f32 + 0.5);
        let better = if more_is_better { value > base * 1.01 } else { value < base * 0.99 };
        let worse = if more_is_better { value < base * 0.99 } else { value > base * 1.01 };
        let color = if better {
            0x8fe57f
        } else if worse {
            0xff8f8f
        } else {
            CREAM
        };
        let unit = if decimals > 0 { "s" } else { "" };
        let y = bar.position.y;
        pen.text(&format!("{value:.decimals$}{unit}"), v2(x, y + 36.0), display(34.0, rgb(color)));
        pen.text(name, v2(x, y + 68.0), body(17.0, rgb(LILAC)));
    }
}
