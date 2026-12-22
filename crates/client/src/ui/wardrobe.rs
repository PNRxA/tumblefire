//! The page for choosing a look: one tab for each part of it, with everything there is, a blob
//! that wears it, and what one has to do for the things one does not have.

use super::blob::{self, Pose, blob};
use super::couch::badge;
use super::extra::Extra;
use super::grid::{Grid, Look, Spec};
use super::kit::*;
use super::pages::{PageNode, name_field, page, pedestal, sync_name, window};
use super::tabs::tabs;
use super::{Action, Ctx, Shared};
use crate::arena::brush::Brush;
use crate::arena::flair;
use crate::couch::SEATS;
use crate::fx::particles::Particles;
use crate::progress::goals::{Goal, Item, Slot};
use godot::classes::Control;
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use tumblefire_core::protocol::PlayerLook;

const TITLES: [&str; 7] = {
    let mut out = [""; 7];
    let mut i = 0;
    while i < 7 {
        out[i] = Slot::ALL[i].title();
        i += 1;
    }
    out
};

fn open(s: &Shared) -> Slot {
    Slot::ALL[s.extra.wardrobe.min(Slot::ALL.len() - 1)]
}

/// Random numbers for looks.
fn dice() -> impl FnMut() -> f32 {
    thread_local!(static COUNT: Cell<u32> = const { Cell::new(0) });
    || {
        COUNT.set(COUNT.get() + 1);
        hash(COUNT.get() * 97 + (time() * 1000.0) as u32)
    }
}

/// Gives somebody something else to wear, from what they have.
pub fn shuffle(s: &mut Shared, seat: usize) {
    s.settings.profiles[seat].look = s.extra.book.seats[seat].shuffled(dice());
    if seat == s.selected {
        s.extra.trying = None;
    }
}

pub fn lock(pen: &mut Pen, at: V2, s: f32, color: Color) {
    pen.arc(at - v2(0.0, s * 0.2), s * 0.45, -3.2, 0.06, s * 0.2, color);
    pen.round(rect(at.x - s * 0.7, at.y - s * 0.15, s * 1.4, s * 1.05), s * 0.25, color);
    pen.circle(at + v2(0.0, s * 0.35), s * 0.2, rgb(INK));
}

fn progress_bar(pen: &mut Pen, r: Rect2, share: f32, color: Color) {
    pen.progress(r, clamp01(share), color, 1);
}

/// `12 of 50`
pub fn count(goal: &Goal, record: &crate::progress::Record) -> String {
    let (now, need) = (goal.progress)(record);
    format!("{} of {need}", now.min(need))
}

/// One thing, on a blob where that makes sense, about `r` in radius around the origin.
pub fn sample(
    pen: &mut Pen,
    item: Item,
    wearer: PlayerLook,
    r: f32,
    stage: &mut Stage,
    live: bool,
) {
    let mut look = wearer;
    let Item(slot, n) = item;
    slot.set(&mut look, n);
    let bare = PlayerLook { hat: 0, ..look };
    match slot {
        Slot::Color => {
            let color = blob::player_color(look);
            pen.circle(V2::ZERO, r * 0.9, color.darkened(0.5));
            pen.circle(V2::ZERO, r * 0.8, color);
        }
        Slot::Hat => blob(pen, v2(0.0, r * 0.42), r * 0.62, look, Pose::default()),
        Slot::Face => {
            blob(pen, V2::ZERO, r * 0.86, bare, Pose { look: V2::ZERO, ..Default::default() })
        }
        Slot::Pattern => blob(pen, V2::ZERO, r * 0.9, bare, Pose::default()),
        Slot::Trail | Slot::Pop => stage.show(pen, bare, slot, r, live),
        Slot::Pose => {
            // Never all in step.
            let t = if live { time() } else { 0.55 + n as f32 * 0.31 };
            let pose = Pose { cheer: Some(t), ..Default::default() };
            blob(pen, v2(0.0, r * 0.3), r * 0.52, look, pose);
        }
    }
}

/// A blob that runs, or bursts, over and over.
#[derive(Default)]
pub struct Stage {
    particles: Particles,
    clock: f32,
    started: bool,
}

/// Seconds between two bursts, and how long the blob is gone.
const POP_EVERY: f32 = 2.4;
const GONE: f32 = 1.2;
/// Radius of the blob for which effects are made.
const R: f32 = 30.0;

impl Stage {
    fn step(&mut self, look: PlayerLook, slot: Slot, dt: f32) {
        let color = blob::player_color(look);
        let before = self.clock;
        self.clock += dt;
        if slot == Slot::Trail {
            let (at, vel) = self.runner();
            flair::trail(&mut self.particles, look.trail, at, vel, R, color, self.clock, dt);
        } else if (before / POP_EVERY).floor() != (self.clock / POP_EVERY).floor() {
            flair::pop(&mut self.particles, look.pop, V2::ZERO, v2(0.0, -0.4), color, R);
        }
        self.particles.update(dt, |_| None);
    }
    /// It runs in a circle: that always stays in view.
    fn runner(&self) -> (V2, V2) {
        let a = self.clock * 3.4;
        let reach = v2(105.0, 48.0);
        (V2::from_angle(a) * reach, V2::from_angle(a + 1.57) * reach * 5.0)
    }

    fn show(&mut self, pen: &mut Pen, look: PlayerLook, slot: Slot, r: f32, live: bool) {
        if !self.started {
            self.started = true;
            // As far as it looks best.
            let ahead = if slot == Slot::Trail { 1.6 } else { POP_EVERY + 0.2 };
            for _ in 0..(ahead * 60.0) as usize {
                self.step(look, slot, 1.0 / 60.0);
            }
            if !live && slot == Slot::Pop {
                self.particles.keep_within(130.0);
            }
        } else if live {
            self.step(look, slot, dt());
        }
        let k = r / R
            * match slot {
                Slot::Trail if live => 0.62,
                // With all of the ring in the cell.
                Slot::Pop if !live => 0.25,
                Slot::Pop => 0.6,
                _ => 0.42,
            };
        let zoom = k * pen.scale();
        let (mut solid, mut glow) = (Brush::zoomed(zoom), Brush::zoomed(zoom));
        self.particles.draw(&mut solid, &mut glow);
        pen.at(V2::ZERO, 0.0, v2(k, k), |pen| {
            pen.mesh(&glow);
            pen.mesh(&solid);
            if slot == Slot::Trail {
                let (at, vel) = self.runner();
                blob(pen, at, R, look, Pose { look: vel.normalized(), ..Default::default() });
            } else if self.clock % POP_EVERY > GONE || self.clock < POP_EVERY {
                let back = ((self.clock % POP_EVERY - GONE) / 0.25).min(1.0);
                blob(pen, V2::ZERO, R * back_out(back).max(0.01), look, Pose::default());
            }
        });
    }
}

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(90.0, 110.0, 1740.0, 880.0);
    window(ctx, &root, frame, "YOUR BLOB");

    // ---- the mirror
    let glass = rect(130.0, 180.0, 470.0, 548.0);
    let c = ctx.clone();
    let mut stages: BTreeMap<Item, Stage> = BTreeMap::new();
    let mut mirror = sketch(ctx, &root, glass, move |pen| {
        let s = c.shared.borrow();
        let look = s.mirror();
        let all = Rect2::new(V2::ZERO, glass.size);
        // A poster of whoever it is.
        pen.fill(all, rgb(PAPER));
        let photo = all.grow(-14.0);
        let own = blob::player_color(look);
        pen.portrait_plate(photo, mix(own, rgb(PANEL_HI), 0.55));
        let slot = open(&s);
        match slot {
            Slot::Trail | Slot::Pop => {
                let item = Item(slot, slot.get(look));
                let stage = stages.entry(item).or_default();
                pen.at(all.size / 2.0, 0.0, V2::ONE, |pen| stage.show(pen, look, slot, 95.0, true));
            }
            Slot::Pose => {
                let ground = v2(235.0, 410.0);
                pen.ellipse(ground + v2(0.0, 26.0), v2(180.0, 40.0), rgb(INK));
                let pose = Pose { cheer: Some(time()), ..Default::default() };
                blob(pen, ground - v2(0.0, 84.0), 84.0, look, pose);
            }
            _ => pedestal(pen, v2(235.0, 420.0), 125.0, look),
        }
        if let Some(item) = s.extra.trying {
            let text = format!("Trying on: {}", item.name());
            let style = stencil(26.0, rgb(INK));
            let w = pen.width(&text, style).min(400.0) + 40.0;
            pen.note(rect(235.0 - w / 2.0, 488.0, w, 46.0), rgb(YELLOW));
            pen.text_fit(&text, v2(235.0, 511.0), 400.0, style);
        }
        drop(s);
        stages.retain(|i, _| i.0 == slot);
    });
    mirror.set_clip_contents(true);
    // Whose it is, with several people.
    for seat in 0..SEATS {
        let at = rect(146.0 + seat as f32 * 66.0, 194.0, 56.0, 56.0);
        let c = ctx.clone();
        let mut b = bare_button(ctx, &root, at, ("ui_hover", "ui_click"), move || {
            c.shared.borrow_mut().extra.trying = None;
            c.act(Action::Seat(seat));
        });
        let (me, c) = (b.clone(), ctx.clone());
        drawn(ctx, &b, move |pen| {
            let s = c.shared.borrow();
            let mid = v2(28.0, 28.0);
            if s.selected == seat || focused(&me) || me.is_hovered() {
                let square = Rect2::new(V2::ZERO, v2(56.0, 56.0));
                pen.fill(square, rgb(INK));
                let lit = if focused(&me) || s.selected == seat { YELLOW } else { PAPER };
                pen.fill(square.grow(-3.0), rgb(lit));
            }
            badge(pen, mid, seat, blob::player_color(s.settings.profiles[seat].look), 23.0);
        });
        let c = ctx.clone();
        sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
            let s = c.shared.borrow();
            let on = s.couch() && s.seats.iter().any(|x| x.slot == seat);
            drop(s);
            if b.is_visible() != on {
                b.set_visible(on);
            }
        });
    }
    let name = name_field(ctx, &root, rect(130.0, 750.0, 470.0, 70.0));
    let c = ctx.clone();
    button(ctx, &root, rect(130.0, 858.0, 225.0, 76.0), "SHUFFLE", VIOLET, move || {
        let s = &mut *c.shared.borrow_mut();
        shuffle(s, s.selected);
        c.act(Action::ProfileChanged);
    });
    let c = ctx.clone();
    button(ctx, &root, rect(375.0, 858.0, 225.0, 76.0), "DONE", GO, move || c.act(Action::Back));

    // ---- the shelves
    let which: fn(&mut Extra) -> &mut usize = |e| &mut e.wardrobe;
    let bar = tabs(ctx, &root, rect(630.0, 182.0, 1160.0, 56.0), &TITLES, which);
    let c = ctx.clone();
    let count_all = move || open(&c.shared.borrow()).count() as usize;
    let c = ctx.clone();
    let choose = move |i: usize| {
        let s = &mut *c.shared.borrow_mut();
        let item = Item(open(s), i as u8);
        if s.record().has(item) {
            s.extra.trying = None;
            let Item(slot, n) = item;
            slot.set(&mut s.settings.profiles[s.selected].look, n);
            c.act(Action::ProfileChanged);
        } else {
            s.extra.trying = (s.extra.trying != Some(item)).then_some(item);
        }
    };
    let stages: RefCell<BTreeMap<(Item, u8), Stage>> = RefCell::default();
    let c = ctx.clone();
    let mut seen = 0;
    let cell = move |pen: &mut Pen, i: usize, size: V2, look: Look| {
        let mut s = c.shared.borrow_mut();
        let (slot, wearer) = (open(&s), s.mirror());
        if seen != s.extra.wardrobe {
            seen = s.extra.wardrobe;
            stages.borrow_mut().clear();
        }
        let item = Item(slot, i as u8);
        let own = s.settings.profiles[s.selected].look;
        let (has, fresh) = (s.record().has(item), s.record().fresh.contains(&item));
        let worn = slot.get(own) == item.1;
        let tried = s.extra.trying == Some(item);
        // A small print of it, with its name on the white below.
        let hold = Hold { lit: worn, hot: look.hot || tried, ..Default::default() };
        let by = pen.bill(rect(2.0, 2.0, size.x - 7.0, size.y - 9.0), rgb(QUIET), hold);
        let photo = rect(12.0 + by.x, 12.0 + by.y, size.x - 27.0, size.y - 58.0);
        pen.fill(photo, rgb(if has { PANEL_HI } else { NIGHT }));
        let live = look.hot || (look.selected && nav()) || tried;
        let mut stages = stages.borrow_mut();
        let stage = stages.entry((item, wearer.color)).or_default();
        let k = if live { 1.08 } else { 1.0 };
        pen.at(photo.center() + v2(0.0, 1.0), 0.0, v2(k, k), |pen| {
            pen.faded(if has { 1.0 } else { 0.42 }, |pen| {
                sample(pen, item, wearer, 42.0, stage, live);
            });
        });
        pen.photo(photo, false, false);
        let name = item.name().to_uppercase();
        let at = v2(photo.center().x, size.y - 22.0 + by.y);
        pen.text_fit(&name, at, size.x - 30.0, stencil(21.0, rgb(INK)));
        let corner = v2(photo.end().x - 14.0, photo.position.y + 14.0);
        if worn {
            pen.tick(corner, 13.0, true, false);
        } else if !has {
            pen.fill(Rect2::new(corner - v2(16.0, 16.0), v2(32.0, 32.0)), rgb(INK));
            lock(pen, corner - v2(0.0, 1.0), 11.0, rgb(PAPER));
            if let Some(goal) = item.goal() {
                let bar =
                    rect(photo.position.x + 8.0, photo.end().y - 16.0, photo.size.x - 16.0, 9.0);
                progress_bar(pen, bar, goal.share(s.record()), rgb(YELLOW));
            }
        } else if fresh {
            pen.at(v2(36.0, 20.0), -0.1, V2::ONE, |pen| {
                pen.tag("NEW", V2::ZERO, 28.0, rgb(ORANGE));
            });
            if live {
                let seat = s.selected;
                s.extra.book.seats[seat].fresh.remove(&item);
            }
        }
    };
    let spec = Spec { columns: 6, height: 158.0, gap: 14.0 };
    let area = rect(630.0, 256.0, 1170.0, 528.0);
    let grid = Grid::new(ctx, &root, area, spec, count_all, choose, cell);

    // ---- about the current one
    let info = rect(640.0, 806.0, 1140.0, 150.0);
    let (c, g) = (ctx.clone(), grid.clone());
    let mut tab = 0;
    sketch(ctx, &root, info, move |pen| {
        let s = c.shared.borrow();
        if tab != s.extra.wardrobe {
            tab = s.extra.wardrobe;
            g.rewind();
            return;
        }
        let slot = open(&s);
        pen.slip(Rect2::new(V2::ZERO, info.size));
        let item = Item(slot, (g.current() as u8).min(slot.count() - 1));
        let r = s.record();
        pen.text(&item.name().to_uppercase(), v2(30.0, 44.0), stencil(42.0, rgb(INK)).left());
        let owned = (0..slot.count()).filter(|&n| r.has(Item(slot, n))).count();
        let line = format!("{owned} of {} unlocked", slot.count());
        pen.text(&line, v2(info.size.x - 30.0, 42.0), body(26.0, rgb(INK)).right());
        let y = 98.0;
        match item.goal().filter(|_| !r.has(item)) {
            Some(goal) => {
                pen.fill(rect(26.0, y - 24.0, 48.0, 48.0), rgb(INK));
                lock(pen, v2(50.0, y - 2.0), 16.0, rgb(YELLOW));
                let title = stencil(28.0, rgb(INK)).left();
                pen.text(goal.title, v2(90.0, y - 15.0), title);
                pen.text(goal.text, v2(90.0, y + 16.0), body(26.0, rgb(INK)).left());
                let bar = rect(info.size.x - 400.0, y - 8.0, 370.0, 22.0);
                progress_bar(pen, bar, goal.share(r), rgb(YELLOW));
                let style = stencil(22.0, rgb(INK)).right();
                pen.text(&count(goal, r), v2(info.size.x - 30.0, y + 32.0), style);
            }
            None => {
                let text = match item.goal() {
                    Some(goal) => format!("Yours, for \"{}\": {}", goal.title, goal.text),
                    None if item.1 == 0 && slot != Slot::Color => "Plain and simple.".into(),
                    None => "Everybody has this one.".into(),
                };
                pen.text_fit(&text, v2(30.0, y), info.size.x - 60.0, body(27.0, rgb(INK)).left());
            }
        }
    });

    let mut node = PageNode::new(root, &bar.buttons[0]);
    let mut sync = sync_name(ctx, name);
    let c = ctx.clone();
    node.refresh = Box::new(move || {
        sync();
        c.shared.borrow_mut().extra.trying = None;
    });
    node
}
