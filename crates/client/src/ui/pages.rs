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
use super::wall::{self, logo};
use super::{Action, Ctx, Page, Shared, codex, data, howto, profile, range, wardrobe};
use super::{browser, lobby, online};
use crate::app::{Remedy, Via};
use crate::couch::{Device, SEATS};
use crate::net::online::Role;
use crate::settings::{normalize_code, normalize_server};
use godot::classes::control::{FocusMode, MouseFilter};
use godot::classes::{Control, LineEdit};
use godot::prelude::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::f32::consts::TAU;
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
        (Page::Friend, online::friend(ctx, root)),
        (Page::Online, online::host(ctx, root)),
        (Page::Ending, online::ending(ctx, root)),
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
    sketch(ctx, parent, r, move |pen| {
        let r = Rect2::new(V2::ZERO, r.size);
        pen.panel(r, 36.0);
        pen.title_tab(title(&c.shared.borrow()), v2(r.size.x / 2.0, 2.0));
    });
}

fn label(ctx: &Ctx, parent: &Gd<Control>, at: V2, text: &'static str, style: Text) {
    sketch(ctx, parent, Rect2::new(at, V2::ONE), move |pen| pen.text(text, V2::ZERO, style));
}

// ---------------------------------------------------------------- backgrounds

/// Darkens the game behind a page.
pub fn dim(ctx: &Ctx, root: &Gd<Control>) -> Gd<Control> {
    sketch(ctx, root, rect(0.0, 0.0, W, H), |pen| {
        pen.shade(0.72);
    })
}

// ---------------------------------------------------------------- menu

fn menu(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    sketch(ctx, &root, rect(W / 2.0, 205.0, 1.0, 1.0), |pen| logo(pen, 225.0));
    sketch(ctx, &root, rect(0.0, 0.0, W, H), wall::graffiti);
    label(
        ctx,
        &root,
        v2(W / 2.0, 384.0),
        "Physics. Firearms. Poor decisions. Post no bills.",
        body(32.0, rgb(PAPER)).on_wall(),
    );

    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let icon_button = |r: Rect2, icon: &'static str, text: &'static str, color: u32, a: Action| {
        button_with(ctx, &root, r, color, act(a), move |pen, size| {
            let style = label_style(size.y * 0.43);
            let s = size.y * 0.24;
            let w = pen.width(text, style).min(size.x - s * 4.5);
            let x = (size.x - w - s * 3.0) / 2.0;
            glyph(pen, icon, v2(x + s, size.y / 2.0), s, rgb(PAPER), rgb(color));
            pen.text_fit(text, v2(x + s * 3.0, size.y / 2.0), size.x - s * 4.5, style.left());
        })
    };
    let (x, w) = (230.0, 640.0);
    let quick = Action::PlayOnline(RoomSelector::Quick);
    let private = Action::Setup(Purpose::Create { public: false });
    let play = icon_button(rect(x, 428.0, w, 96.0), "bolt", "QUICK PLAY", ORANGE, quick);
    let half = (w - 24.0) / 2.0;
    let next = x + half + 24.0;
    let browse = Action::Open(Page::Browser);
    let open = |p| Action::Open(p);
    let green = GO;
    let violet = VIOLET;
    let purple = PLAIN;
    let offline = Action::Setup(Purpose::Offline);
    let rows = [
        [("eye", "FIND A ROOM", BLUE, browse), ("jump", "ROOM CODE", BLUE, open(Page::Join))],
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
            icon_button(rect(x, 620.0 + i as f32 * 80.0, half, 68.0), icon, text, color, action);
        }
    }
    // Without anybody's server.
    let home = Action::Setup(Purpose::Home);
    let mut friends = vec![];
    for (icon, text, more, action, x) in [
        ("people", "HOST ONLINE", "Friends join you with a code", home, x),
        ("plus", "JOIN WITH CODE", "Into a friend's game", open(Page::Friend), next),
    ] {
        let c = ctx.clone();
        let r = rect(x, 540.0, half, 68.0);
        let b = button_with(ctx, &root, r, BLUE, act(action), move |pen, size| {
            let ready = c.shared.borrow().online.available;
            let (s, back) = (17.0, rgb(if ready { BLUE } else { GREY }));
            glyph(pen, icon, v2(33.0, size.y / 2.0), s, rgb(PAPER), back);
            let (x, room) = (64.0, size.x - 78.0);
            pen.text_fit(text, v2(x, 24.0), room, label_style(29.0).left());
            let more = if ready { more } else { online::NOT_SET_UP };
            pen.text_fit(more, v2(x, 49.0), room, body(19.0, rgb(PAPER)).left());
        });
        friends.push(b);
    }
    // The wide button above them is nearer to each than the other one.
    let (left, right) = (&friends[0], &friends[1]);
    left.clone().set_focus_neighbor(godot::builtin::Side::RIGHT, &left.get_path_to(right));
    right.clone().set_focus_neighbor(godot::builtin::Side::LEFT, &right.get_path_to(left));
    let c = ctx.clone();
    sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        let off = !c.shared.borrow().online.available;
        for b in &mut friends {
            if b.is_disabled() != off {
                b.set_disabled(off);
            }
        }
    });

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
    button(ctx, &root, rect(x, 588.0, 298.0, 58.0), "CUSTOMISE", VIOLET, a);
    let a = act(Action::Open(Page::Profile));
    button(ctx, &root, rect(x, 662.0, 298.0, 54.0), "PROFILE", PLAIN, a);
    strip(ctx, &root, rect(1090.0, 772.0, 620.0, 146.0));
    let c = ctx.clone();
    sketch(ctx, &root, rect(1090.0, 936.0, 620.0, 108.0), move |pen| {
        for (text, y) in c.shared.borrow().trouble.iter().zip([22.0, 80.0]) {
            pen.complaint(text, v2(0.0, y), 620.0);
        }
    });

    let c = ctx.clone();
    sketch(ctx, &root, rect(W / 2.0, 1052.0, 1.0, 1.0), move |pen| {
        let server = c.shared.borrow().settings.server.clone();
        let line = format!("v{}   |   server: {server}", env!("CARGO_PKG_VERSION"));
        pen.text(&line, V2::ZERO, body(20.0, rgb(PAPER)).outline(4.0));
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
                pen.focus_ring(all);
            }
            let Some(seat) = s.seats.iter().find(|x| x.slot == slot) else {
                // Only the next one says how it works.
                let next = (0..SEATS).find(|i| s.seats.iter().all(|x| x.slot != *i));
                let fill = mix(rgb(INK), rgb(PANEL), 0.4 + 0.6 * hover);
                pen.boxed(all, 24.0, Some(fill), Some((3.0, rgb(PANEL_HI))), None);
                let bright = rgb(if next == Some(slot) { PAPER } else { GREY });
                glyph(pen, "plus", v2(mid, 44.0), 17.0, bright, rgb(INK));
                if next == Some(slot) {
                    pen.text("PRESS A", v2(mid, 88.0), display(24.0, rgb(PAPER)));
                    pen.text("to join in", v2(mid, 114.0), body(20.0, rgb(PAPER_EDGE)));
                }
                return;
            };
            let profile = &s.settings.profiles[slot];
            let color = blob::player_color(profile.look);
            let chosen = s.selected == slot && s.couch();
            let fill = mix(rgb(PANEL), color, 0.12 + 0.1 * hover + 0.14 * chosen as u8 as f32);
            let border = if chosen { (5.0, rgb(PAPER)) } else { (3.0, color) };
            pen.boxed(all, 24.0, Some(fill), Some(border), None);
            let hop = (time() * 3.0 + slot as f32).sin().abs();
            let pose = Pose { squash: 0.94 + 0.08 * hop, ..Default::default() };
            blob(pen, v2(mid, 61.0 - hop * 5.0), 25.0, profile.look, pose);
            badge(pen, v2(24.0, 20.0), slot, color, 18.0);
            let ink = rgb(if seat.lost.is_some() { RED } else { QUIET });
            device_glyph(pen, v2(tile.size.x - 25.0, 20.0), 9.5, seat.device, ink);
            let style = display(19.0, rgb(PAPER));
            pen.text_fit(&profile.name, v2(mid, 109.0), tile.size.x - 16.0, style);
            let hint = match seat.device {
                _ if seat.leaving > 0.0 => "leaving...",
                _ if seat.lost.is_some() => "not connected",
                Device::Pad(_) if s.couch() => "Y: new look",
                Device::Pad(_) => "gamepad",
                Device::Keyboard => "keyboard",
            };
            pen.text(hint, v2(mid, 130.0), body(18.0, rgb(PAPER_EDGE)));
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
            let back = rgb(if me.is_hovered() { RED } else { PAPER_EDGE });
            pen.stamp("cross", v2(20.0, 20.0), 14.0, rgb(INK), back);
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

/// What somebody has put into the field for the code of a room.
#[derive(Debug, PartialEq)]
enum Typed {
    /// A room's, or a part of one.
    Room(String),
    /// A friend's, which is longer.
    Friend(String),
}

fn sort_out(text: &str) -> Typed {
    let letters = text.chars().filter(char::is_ascii_alphanumeric).count();
    if letters <= ROOM_CODE_LEN {
        return Typed::Room(normalize_code(text));
    }
    if let Some(code) = online::find_code(text) {
        return Typed::Friend(code);
    }
    // In a message; they have no vowels, unlike words.
    let mut words = text.split(|c: char| !c.is_ascii_alphanumeric());
    let room = |w: &&str| {
        let vowel = |c: char| "AEIOUY".contains(c.to_ascii_uppercase());
        w.len() == ROOM_CODE_LEN && w.chars().all(|c| c.is_ascii_alphabetic() && !vowel(c))
    };
    if let Some(code) = words.find(room) {
        return Typed::Room(normalize_code(code));
    }
    online::read(text).map_or(Typed::Room(String::new()), Typed::Friend)
}

fn join(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(560.0, 270.0, 800.0, 520.0);
    // Also where one ends up after entering a code that does not exist.
    let wrong = |s: &Shared| {
        matches!(s.remedy, Remedy::EnterCode(_)) && !matches!(s.via, Some(Via::Code(_)))
    };
    // What has been typed is a friend's code, which is of no use here.
    let astray = Rc::new(Cell::new(false));
    window_with(ctx, &root, frame, move |s| if wrong(s) { "COULDN'T JOIN" } else { "JOIN A ROOM" });
    let c = ctx.clone();
    sketch(ctx, &root, rect(W / 2.0, 368.0, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        // The ticket that the code goes on.
        pen.at(v2(0.0, 112.0), -0.012, V2::ONE, |pen| {
            pen.poster(v2(640.0, 300.0), rgb(if wrong(&s) { BAD_ON_PAPER } else { BLUE }));
        });
        if wrong(&s) {
            pen.paragraph(&s.reason, v2(0.0, 11.0), 560.0, body(26.0, rgb(BAD_ON_PAPER)));
        } else {
            let hint = "The code of a room on the server";
            pen.text(hint, v2(0.0, 6.0), body(30.0, rgb(INK)));
        }
    });
    // Long enough for a whole message.
    let code = line_edit(&root, rect(710.0, 424.0, 500.0, 124.0), "", 4000, 82);
    let (mut me, c, lost) = (code.clone(), ctx.clone(), astray.clone());
    code.signals().text_changed().connect(move |text: GString| {
        let text = text.to_string();
        let left = text.chars().take(me.get_caret_column() as usize);
        let caret = left.filter(char::is_ascii_alphanumeric).count();
        let there = c.shared.borrow().online.available;
        let fixed = match sort_out(&text) {
            Typed::Friend(code) if there => return c.act(Action::TypeFriend(code)),
            Typed::Friend(code) => {
                lost.set(true);
                normalize_code(&code)
            }
            Typed::Room(code) => {
                lost.set(false);
                code
            }
        };
        if fixed != text {
            me.set_text(&fixed);
            me.set_caret_column(caret.min(fixed.len()) as i32);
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
    let r = rect(840.0, 662.0, 270.0, 90.0);
    button(ctx, &root, r, "JOIN", GO, submit(ctx.clone(), code.clone(), false));
    let r = rect(1130.0, 662.0, 190.0, 90.0);
    button(ctx, &root, r, "WATCH", PLAIN, submit(ctx.clone(), code.clone(), true));
    let c = ctx.clone();
    button(ctx, &root, rect(600.0, 662.0, 220.0, 90.0), "BACK", GREY, move || c.act(Action::Back));
    let (c, lost) = (ctx.clone(), astray.clone());
    sketch(ctx, &root, rect(W / 2.0, 592.0, 1.0, 1.0), move |pen| {
        let line = match lost.get() {
            true => format!("That is a friend's code. {}.", online::NOT_SET_UP),
            false => format!("on {}", c.shared.borrow().server),
        };
        pen.text_fit(&line, v2(0.0, -14.0), 560.0, body(23.0, rgb(INK)));
    });
    let mut field = code.clone();
    let mut node = PageNode::new(root, &code);
    let (c, lost) = (ctx.clone(), astray);
    // Selected as soon as the field gets the focus, so that typing replaces it.
    node.refresh = Box::new(move || {
        lost.set(false);
        match &c.shared.borrow().remedy {
            Remedy::EnterCode(code) if code.len() == ROOM_CODE_LEN => field.set_text(code),
            _ => field.set_text(""),
        }
    });
    node
}

// ---------------------------------------------------------------- settings

fn settings(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(170.0, 120.0, 1580.0, 850.0);
    window(ctx, &root, frame, "SETTINGS");
    let heading = |at: V2, text: &'static str| {
        sketch(ctx, &root, Rect2::new(at, V2::ONE), move |pen| {
            pen.strip(text, V2::ZERO, 32.0, rgb(YELLOW));
        });
    };
    for r in [
        rect(206.0, 252.0, 744.0, 206.0),
        rect(206.0, 526.0, 744.0, 230.0),
        rect(206.0, 824.0, 744.0, 118.0),
    ] {
        sketch(ctx, &root, r, move |pen| pen.slip(Rect2::new(V2::ZERO, r.size)));
    }
    let text = body(29.0, rgb(INK)).left();
    let s = ctx.shared.borrow().settings.clone();

    let (x, field) = (240.0, 470.0);
    heading(v2(x - 40.0, 224.0), "SOUND");
    type Get = fn(&mut crate::settings::Settings) -> &mut f32;
    let sliders: [(&'static str, f32, u32, Get); 4] = [
        ("Everything", 292.0, ORANGE, |s| &mut s.master),
        ("Music", 355.0, BLUE, |s| &mut s.music),
        ("Effects", 418.0, BLUE, |s| &mut s.sfx),
        ("Screen shake", 559.0, GREEN, |s| &mut s.shake),
    ];
    let mut first = None;
    for (name, y, color, get) in sliders {
        label(ctx, &root, v2(x, y), name, text);
        let c = ctx.clone();
        let initial = *get(&mut s.clone());
        let node =
            slider(ctx, &root, rect(field, y - 24.0, 330.0, 48.0), initial, color, move |v| {
                *get(&mut c.shared.borrow_mut().settings) = v;
                c.act(Action::SettingsChanged);
            });
        let c = ctx.clone();
        sketch(ctx, &root, rect(field + 446.0, y, 1.0, 1.0), move |pen| {
            let v = *get(&mut c.shared.borrow().settings.clone());
            pen.text(&format!("{:.0}%", v * 100.0), V2::ZERO, stencil(31.0, rgb(INK)).right());
        });
        first.get_or_insert(node);
    }
    heading(v2(x - 40.0, 498.0), "SCREEN");
    heading(v2(x - 40.0, 796.0), "ONLINE");
    type Flag = fn(&mut crate::settings::Settings) -> &mut bool;
    let toggles: [(&'static str, f32, Flag); 4] = [
        ("Reduce screen effects", 614.0, |s| &mut s.calm),
        ("Fullscreen", 669.0, |s| &mut s.fullscreen),
        ("V-sync", 724.0, |s| &mut s.vsync),
        ("Instant controls", 857.0, |s| &mut s.prediction),
    ];
    for (name, y, get) in toggles {
        label(ctx, &root, v2(x, y), name, text);
        let c = ctx.clone();
        let initial = *get(&mut s.clone());
        toggle(ctx, &root, rect(field + 20.0, y - 22.0, 104.0, 44.0), initial, move |v| {
            *get(&mut c.shared.borrow_mut().settings) = v;
            c.act(Action::SettingsChanged);
        });
    }

    label(ctx, &root, v2(x, 910.0), "Relay only", text);
    online::relay_switch(ctx, &root, rect(field + 20.0, 888.0, 104.0, 44.0));
    let c = ctx.clone();
    sketch(ctx, &root, rect(field + 146.0, 910.0, 1.0, 1.0), move |pen| {
        // Connections stay as they were made.
        let hint = match c.shared.borrow().online.role {
            Role::None => &[
                "Hides your IP address from other players,",
                "not from the Lilypad server. It is slower,",
                "and leaves your router alone.",
            ][..],
            _ => &["from the next game on"],
        };
        // There is more room above.
        let top = (hint.len() - 1) as f32 * -15.5;
        for (i, line) in hint.iter().enumerate() {
            let at = v2(0.0, top + 22.0 * i as f32);
            pen.text_fit(line, at, 318.0, body(20.0, rgb(INK)).left());
        }
    });

    let x = 1000.0;
    heading(v2(x, 224.0), "SERVER");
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

    heading(v2(x, 368.0), "CONTROLS");
    let c = ctx.clone();
    sketch(ctx, &root, rect(x, 400.0, 690.0, 340.0), move |pen| {
        let rows = controls::overview(&c.shared.borrow().settings.controls);
        let h = 34.0;
        pen.slip(rect(2.0, -4.0, 684.0, 350.0));
        for (i, (what, keys, pad)) in rows.iter().enumerate() {
            let y = i as f32 * h;
            if i > 0 {
                pen.fill(rect(14.0, y, 660.0, 2.0), rgb(INK).with_alpha(0.22));
            }
            let (y, bold) = (y + h / 2.0 + 1.0, body(24.0, rgb(INK)).left());
            pen.text(what, v2(18.0, y), body(23.0, rgb(INK).with_alpha(0.8)).left());
            pen.text_fit(keys, v2(240.0, y), 224.0, bold);
            pen.text_fit(pad, v2(478.0, y), 194.0, bold);
        }
    });
    let c = ctx.clone();
    let r = rect(x, 760.0, 690.0, 68.0);
    button(ctx, &root, r, "CHANGE CONTROLS", PLAIN, move || c.act(Action::Open(Page::Controls)));
    let c = ctx.clone();
    let r = rect(x, 850.0, 334.0, 76.0);
    button(ctx, &root, r, "STATS FILE", PLAIN, move || c.act(Action::Open(Page::Data)));
    let c = ctx.clone();
    let r = rect(x + 356.0, 850.0, 334.0, 76.0);
    button(ctx, &root, r, "DONE", GO, move || c.act(Action::Back));
    PageNode::new(root, first.as_ref().expect("there are sliders"))
}

// ---------------------------------------------------------------- connecting, disconnected

fn connecting(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let c = ctx.clone();
    let frame = rect(560.0, 300.0, 800.0, 420.0);
    sketch(ctx, &root, frame, move |pen| {
        let s = c.shared.borrow();
        let x = frame.size.x / 2.0;
        pen.at(frame.size / 2.0, -0.012, V2::ONE, |pen| pen.poster(frame.size, rgb(BLUE)));
        // They run along a line of barrier tape.
        pen.fill(rect(40.0, 146.0, frame.size.x - 80.0, 6.0), rgb(INK));
        let dots = ".".repeat(1 + (time() * 2.5) as usize % 3);
        let title = if s.reconnecting { "RECONNECTING" } else { "CONNECTING" };
        let style = display(72.0, rgb(INK));
        let w = pen.width(title, style);
        pen.text(title, v2(x - 14.0, 206.0), style);
        pen.text(&dots, v2(x - 14.0 + w / 2.0 + 6.0, 206.0), style.left());
        pen.text_fit(&s.target, v2(x, 264.0), 700.0, body(29.0, rgb(INK)));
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
    matches!(s.remedy, Remedy::QuickPlay | Remedy::Banned) && !matches!(s.via, Some(Via::Code(_)))
}
/// What there is to do about it, and what the button for that says.
fn way_out(s: &Shared) -> (&'static str, Action) {
    match s.remedy {
        Remedy::HostAgain => ("HOST AGAIN", Action::Setup(Purpose::Home)),
        Remedy::Banned if !other_rooms(s) => ("OTHER CODE", Action::Open(Page::Friend)),
        _ if other_rooms(s) => ("QUICK PLAY", Action::PlayOnline(RoomSelector::Quick)),
        _ => ("TRY AGAIN", Action::Retry),
    }
}

fn lost(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(480.0, 250.0, 960.0, 560.0);
    window_with(ctx, &root, frame, |s| match s.remedy {
        Remedy::Banned => "REMOVED",
        Remedy::HostAgain => "GAME OVER",
        _ if s.dropped => "DISCONNECTED",
        _ => "COULDN'T JOIN",
    });
    let c = ctx.clone();
    sketch(ctx, &root, frame, move |pen| {
        let s = c.shared.borrow();
        let x = frame.size.x / 2.0;
        let sway = (time() * 1.6).sin();
        // Pasted up for everybody to see: who it was, and why.
        pen.at(v2(x, 226.0), -0.014, V2::ONE, |pen| {
            pen.poster(v2(850.0, 352.0), rgb(BAD_ON_PAPER));
            let photo = rect(-140.0, -158.0, 280.0, 190.0);
            pen.portrait_plate(photo, blob::player_color(look_of(&s)));
            pen.photo(photo, false, true);
        });
        let look = PlayerLook { hat: 0, ..look_of(&s) };
        let pose = Pose { dead: true, squash: 0.86 + 0.02 * sway, ..Default::default() };
        blob(pen, v2(x, 190.0), 58.0, look, pose);
        for i in 0..3 {
            let a = time() * 2.0 + i as f32 * TAU / 3.0;
            let at = v2(x, 116.0) + V2::from_angle(a) * v2(66.0, 14.0);
            super::icons::star(pen, at, 13.0, rgb(YELLOW));
        }
        pen.paragraph(&s.reason, v2(x, 322.0), 740.0, body(32.0, rgb(INK)));
    });
    let c = ctx.clone();
    let r = rect(940.0, 680.0, 420.0, 90.0);
    let act = move || {
        let action = way_out(&c.shared.borrow()).1;
        c.act(action);
    };
    let c = ctx.clone();
    let retry = button_with(ctx, &root, r, ORANGE, act, move |pen, size| {
        let label = way_out(&c.shared.borrow()).0;
        pen.text_fit(label, size / 2.0, size.x - 40.0, label_style(size.y * 0.42));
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
    let resume =
        button(ctx, &root, rect(x, 260.0, w, 100.0), "RESUME", ORANGE, act(Action::Resume));
    let c = ctx.clone();
    let setup = act(Action::Setup(Purpose::Live));
    button_with(ctx, &root, rect(x, 384.0, w, 92.0), GO, setup, move |pen, size| {
        let s = c.shared.borrow();
        let Some(hud) = &s.hud else { return };
        let host = hud.hosting().is_some();
        let title = if host { "RULES AND BOTS" } else { "RULES AND PLAYERS" };
        pen.text_fit(title, v2(size.x / 2.0, 34.0), size.x - 30.0, label_style(37.0));
        let line = format!(
            "{}, {} playing",
            super::rules::mode_name(hud.settings.mode),
            hud.players().count()
        );
        pen.text_fit(&line, v2(size.x / 2.0, 66.0), size.x - 30.0, body(20.0, rgb(PAPER)));
    });
    let open = act(Action::Open(Page::Settings));
    let half = (w - 16.0) / 2.0;
    button(ctx, &root, rect(x, 742.0, half, 60.0), "SETTINGS", PLAIN, open);
    let open = act(Action::Open(Page::Codex));
    button(ctx, &root, rect(x + half + 16.0, 742.0, half, 60.0), "CODEX", PLAIN, open);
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
            let action = online::invite_action(&c.shared.borrow());
            if let Some(action) = action {
                stamp.set(time());
                c.act(action);
            }
        },
        {
            let c = ctx.clone();
            move |pen, size| {
                let s = c.shared.borrow();
                let Some(hud) = &s.hud else { return };
                if s.offline {
                    pen.text("OFFLINE GAME", size / 2.0, stencil(32.0, rgb(PAPER_EDGE)));
                    return;
                }
                if online::invite(pen, &s, size) {
                    return;
                }
                let fresh = time() - copied.get() < 1.6;
                let hint = if fresh { "Copied!" } else { "Click to copy, send to friends" };
                let color = rgb(if fresh { GOOD } else { QUIET });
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
    button_with(ctx, parent, r, PLAIN, act, move |pen, size| {
        let s = c.shared.borrow();
        let y = size.y / 2.0;
        let style = label_style((size.y * 0.32).min(26.0)).left();
        let Some((icon, text, team)) = label(&s) else {
            // Only the team can be missing.
            let teams = s.hud.as_ref().is_some_and(|h| h.settings.teams > 0);
            let text = if teams { "Teams: between rounds" } else { "No teams" };
            pen.text_fit(text, size / 2.0, size.x - 20.0, body(20.0, rgb(PAPER)));
            return;
        };
        match team {
            Some(t) => super::teams::emblem(pen, v2(30.0, y), 13.0, t),
            None => glyph(pen, icon, v2(30.0, y), 13.0, rgb(PAPER), rgb(PLAIN)),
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
        pen.glass_rim(all, color, 5.0);
        badge(pen, v2(38.0, 36.0), slot, color, 24.0);
        pen.text_fit(name, v2(74.0, 36.0), r.size.x - 92.0, stencil(29.0, rgb(PAPER)).left());
    });
    let (x, w) = (20.0, r.size.x - 40.0);
    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let at = |i: usize| rect(x, r.position.y + 72.0 + i as f32 * 72.0, w, 56.0);
    let resume = button(ctx, &root, at(0), "RESUME", ORANGE, act(Action::Resume));
    let purple = PLAIN;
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
        let hint = "Losing a round has its upsides: losers pick a card.";
        let mid = r.center() - v2(0.0, 50.0);
        pen.notice(mid, v2(620.0, 360.0), "cards", "No cards yet", hint, rgb(ORANGE));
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
        let style = display((h * 0.34).min(21.0), rgb(PAPER)).left();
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
    pen.well(bar);
    let step = bar.size.x / facts.len() as f32;
    for (i, (name, value, base, decimals, more_is_better)) in facts.into_iter().enumerate() {
        let x = bar.position.x + step * (i as f32 + 0.5);
        let better = if more_is_better { value > base * 1.01 } else { value < base * 0.99 };
        let worse = if more_is_better { value < base * 0.99 } else { value > base * 1.01 };
        let color = if better {
            GOOD
        } else if worse {
            BAD
        } else {
            PAPER
        };
        let unit = if decimals > 0 { "s" } else { "" };
        let y = bar.position.y;
        pen.text(&format!("{value:.decimals$}{unit}"), v2(x, y + 36.0), stencil(39.0, rgb(color)));
        pen.text(name, v2(x, y + 70.0), body(20.0, rgb(PAPER_EDGE)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_of_rooms_and_of_friends() {
        let room = |s: &str| Typed::Room(s.into());
        let friend = |s: &str| Typed::Friend(s.into());
        for (text, what) in [
            ("", room("")),
            ("kq", room("KQ")),
            (" kqxz ", room("KQXZ")),
            ("KQXZB", friend("KQXZ-B")),
            ("7K3M-QX9D", friend("7K3M-QX9D")),
            ("Join me: 7K3M-QX9D", friend("7K3M-QX9D")),
            ("Come to room KQXZ!", room("KQXZ")),
            ("room KQXZ", room("KQXZ")),
            // Nothing is better than something wrong.
            ("Where are you all?", room("")),
        ] {
            assert_eq!(sort_out(text), what, "{text:?}");
        }
    }
}
