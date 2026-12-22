//! The practice range: the page where everything about it is set, and what is measured there.

use super::blob::{self, Pose, blob};
use super::cards;
use super::couch::key_cap;
use super::grid::{Grid, Look, Spec};
use super::icons::glyph;
use super::kit::*;
use super::pages::{PageNode, page, window};
use super::tabs::cycle;
use super::{Action, Ctx, Page, Shared};
use crate::controls::Deed;
use crate::net::range::{Habit, Order, Setup};
use godot::classes::Control;
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use tumblefire_core::cards::CARDS;
use tumblefire_core::maps;
use tumblefire_core::protocol::{BotLevel, PlayerId, RosterEntry};

fn habit_name(h: Habit) -> &'static str {
    match h {
        Habit::Still => "STANDING STILL",
        Habit::Moving => "MOVING ABOUT",
        Habit::Fighting => "SHOOTING BACK",
    }
}
pub fn level_name(level: BotLevel) -> &'static str {
    match level {
        BotLevel::Beginner => "BEGINNER",
        BotLevel::Easy => "EASY",
        BotLevel::Medium => "MEDIUM",
        BotLevel::Hard => "HARD",
        BotLevel::Expert => "EXPERT",
    }
}

/// Whose cards are being changed.
fn me(s: &Shared) -> Option<&RosterEntry> {
    let hud = s.hud.as_ref()?;
    let local = hud.local(s.selected).or(hud.locals.first())?;
    hud.roster.get(&local.id)
}
fn next<T: Copy + PartialEq>(all: &[T], now: T) -> T {
    let i = all.iter().position(|a| *a == now).map_or(0, |i| i + 1);
    all[i % all.len()]
}

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let left = rect(80.0, 110.0, 560.0, 880.0);
    window(ctx, &root, left, "PRACTICE");
    let order = |o: Order| {
        let c = ctx.clone();
        move || c.act(Action::Range(o.clone()))
    };
    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let (x, w) = (120.0, 480.0);
    let first =
        button(ctx, &root, rect(x, 176.0, w, 88.0), "BACK TO IT", ORANGE, act(Action::Back));

    let label = |y: f32, text: &'static str| {
        sketch(ctx, &root, rect(x + 4.0, y, 1.0, 1.0), move |pen| {
            pen.strip(text, v2(-10.0, 0.0), 23.0, rgb(YELLOW));
        });
    };
    // Where
    let names: Rc<Vec<(String, String)>> =
        Rc::new(maps::all().into_iter().map(|m| (maps::slug(&m.name), m.name)).collect());
    label(298.0, "MAP");
    for (dx, icon, by) in [(0.0, "left", -1i32), (w - 66.0, "right", 1)] {
        let (c, names) = (ctx.clone(), names.clone());
        let go = move || {
            let now = c.shared.borrow().extra.range.as_ref().map(|r| r.map.clone());
            let i = names.iter().position(|n| Some(&n.0) == now.as_ref()).unwrap_or(0) as i32;
            let to = (i + by).rem_euclid(names.len() as i32) as usize;
            c.act(Action::Range(Order::Map(names[to].0.clone())));
        };
        button_with(ctx, &root, rect(x + dx, 320.0, 66.0, 62.0), PLAIN, go, move |pen, size| {
            glyph(pen, icon, size / 2.0, 15.0, rgb(PAPER), rgb(INK));
        });
    }
    let c = ctx.clone();
    sketch(ctx, &root, rect(x + 80.0, 320.0, w - 160.0, 62.0), move |pen| {
        let s = c.shared.borrow();
        let now = s.extra.range.as_ref().map(|r| r.map.as_str()).unwrap_or_default();
        let name = names.iter().find(|n| n.0 == now).map_or(now, |n| n.1.as_str());
        let r = Rect2::new(V2::ZERO, v2(w - 160.0, 62.0));
        pen.slip(r);
        pen.text_fit(&name.to_uppercase(), r.center(), r.size.x - 24.0, stencil(32.0, rgb(INK)));
    });

    // Who
    label(414.0, "TARGETS");
    let habit = Rc::new(Cell::new(Habit::Still));
    let level = Rc::new(Cell::new(BotLevel::Medium));
    let half = (w - 14.0) / 2.0;
    let (h, get) = (habit.clone(), habit.clone());
    let value = move |_: &Shared| habit_name(get.get()).to_string();
    cycle(ctx, &root, rect(x, 436.0, half, 62.0), "The next one is", value, move || {
        h.set(next(&Habit::ALL, h.get()));
    });
    let (l, get, h) = (level.clone(), level.clone(), habit.clone());
    let value = move |_: &Shared| match h.get() {
        Habit::Fighting => level_name(get.get()).to_string(),
        _ => "-".into(),
    };
    cycle(ctx, &root, rect(x + half + 14.0, 436.0, half, 62.0), "and plays", value, move || {
        l.set(next(&BotLevel::ALL, l.get()));
    });
    let third = (w - 28.0) / 3.0;
    let c = ctx.clone();
    button(ctx, &root, rect(x, 512.0, third, 58.0), "ADD", GO, move || {
        c.act(Action::Range(Order::AddTarget { habit: habit.get(), level: level.get() }));
    });
    let r = rect(x + third + 14.0, 512.0, third, 58.0);
    button(ctx, &root, r, "REMOVE", PLAIN, order(Order::RemoveTarget));
    let r = rect(x + 2.0 * (third + 14.0), 512.0, third, 58.0);
    button(ctx, &root, r, "CLEAR", PLAIN, order(Order::ClearTargets));
    let c = ctx.clone();
    sketch(ctx, &root, rect(x, 580.0, w, 52.0), move |pen| {
        let s = c.shared.borrow();
        let (Some(range), Some(hud)) = (&s.extra.range, &s.hud) else { return };
        if range.targets.is_empty() {
            pen.text("Nobody to shoot at", v2(w / 2.0, 26.0), body(24.0, rgb(PAPER_EDGE)));
        }
        for (i, (id, habit, _)) in range.targets.iter().enumerate() {
            let at = v2(28.0 + i as f32 * 62.0, 26.0);
            let Some(entry) = hud.roster.get(id) else { continue };
            blob(pen, at, 18.0, entry.look, Pose::default());
            let icon = match habit {
                Habit::Still => continue,
                Habit::Moving => "right",
                Habit::Fighting => "target",
            };
            pen.stamp(icon, at + v2(17.0, 14.0), 10.0, rgb(INK), rgb(YELLOW));
        }
    });

    // How
    type Get = fn(&Setup) -> bool;
    type Set = fn(bool) -> Order;
    let switches: [(&'static str, Get, Set); 3] = [
        ("Nothing hurts me", |r| r.invulnerable, Order::Invulnerable),
        ("Targets take a beating", |r| r.tough, Order::Tough),
        ("Slow motion", |r| r.slow, Order::SlowMotion),
    ];
    for (i, (name, get, make)) in switches.into_iter().enumerate() {
        let y = 646.0 + i as f32 * 58.0;
        let c = ctx.clone();
        let flip = move || {
            let on = c.shared.borrow().extra.range.as_ref().is_some_and(get);
            c.act(Action::Range(make(!on)));
        };
        let b = bare_button(ctx, &root, rect(x, y, w, 52.0), ("ui_hover", "ui_click"), flip);
        let (c, node) = (ctx.clone(), b.clone());
        let mut on = 0.0;
        drawn(ctx, &b, move |pen| {
            let s = c.shared.borrow();
            ease_to(&mut on, s.extra.range.as_ref().is_some_and(get) as u8 as f32, 18.0);
            let hot = node.is_hovered() || focused(&node);
            let all = rect(0.0, 0.0, w, 52.0);
            pen.round(all, 0.0, rgb(if hot { PANEL_HI } else { NIGHT }));
            if focused(&node) {
                pen.focus_ring(all);
            }
            pen.text(name, v2(18.0, 26.0), body(27.0, rgb(PAPER)).left());
            pen.switch(rect(w - 100.0, 9.0, 84.0, 34.0), on, false);
        });
    }
    let settings = act(Action::Open(Page::Settings));
    button(ctx, &root, rect(x, 846.0, half, 70.0), "SETTINGS", PLAIN, settings);
    let r = rect(x + half + 14.0, 846.0, half, 70.0);
    button(ctx, &root, r, "LEAVE", RED, act(Action::Leave));

    // With what
    let right = rect(670.0, 110.0, 1170.0, 880.0);
    window(ctx, &root, right, "CARDS");
    let c = ctx.clone();
    let choose = move |i: usize| {
        let s = c.shared.borrow();
        let Some(me) = me(&s) else { return };
        let card = &CARDS[i];
        let have = me.cards.iter().filter(|c| **c == card.id).count();
        // Once round: from as many as possible back to none.
        let copies = if have >= card.max_stacks as usize { 0 } else { have + 1 };
        c.act(Action::Range(Order::Card { id: me.id, card: card.id, copies }));
    };
    let c = ctx.clone();
    let cell = move |pen: &mut Pen, i: usize, size: V2, look: Look| {
        let s = c.shared.borrow();
        let card = &CARDS[i];
        let have = me(&s).map_or(0, |r| r.cards.iter().filter(|c| **c == card.id).count());
        let hot = look.hot || (look.selected && nav());
        let color = cards::rarity(card.rarity).1;
        let hold = Hold { lit: have > 0, hot, ..Default::default() };
        let by = pen.bill(rect(2.0, 2.0, size.x - 6.0, size.y - 8.0), color, hold);
        let mid = size.x / 2.0 - 1.0;
        cards::chip(pen, card.id, v2(mid, 42.0) + by, 56.0, 1);
        let (at, ink) = (v2(mid, 85.0) + by, rgb(INK));
        pen.text_fit(&card.name.to_uppercase(), at, size.x - 18.0, stencil(18.0, ink));
        // One dot for each copy there can be.
        let n = card.max_stacks as usize;
        for k in 0..n {
            let at = v2(mid + (k as f32 - (n - 1) as f32 / 2.0) * 14.0, 102.0) + by;
            pen.fill(Rect2::new(at - v2(5.0, 5.0), v2(10.0, 10.0)), ink);
            if k >= have {
                let hole = rgb(if have > 0 { YELLOW } else { PAPER_EDGE });
                pen.fill(Rect2::new(at - v2(3.0, 3.0), v2(6.0, 6.0)), hole);
            }
        }
    };
    let spec = Spec { columns: 9, height: 120.0, gap: 9.0 };
    let area = rect(700.0, 172.0, 1122.0, 590.0);
    let grid = Grid::new(ctx, &root, area, spec, || CARDS.len(), choose, cell);

    let info = rect(710.0, 776.0, 1090.0, 190.0);
    let c = ctx.clone();
    sketch(ctx, &root, info, move |pen| {
        let card = &CARDS[grid.current().min(CARDS.len() - 1)];
        pen.well(Rect2::new(V2::ZERO, info.size));
        cards::row(pen, card.id, rect(14.0, 14.0, 620.0, 120.0), 1, 0.0);
        let style = body(22.0, rgb(PAPER_EDGE)).left();
        pen.text_fit(card.description, v2(20.0, 162.0), 610.0, style);
        let s = c.shared.borrow();
        let Some(me) = me(&s) else { return };
        let stats = tumblefire_core::stats::Stats::from_cards(&me.cards);
        let shot = stats.damage * stats.pellets as f32;
        let facts = [
            ("HEALTH", format!("{:.0}", stats.max_hp)),
            ("A SHOT", format!("{shot:.0}")),
            ("SHOTS", stats.magazine.to_string()),
            ("SPEED", format!("{:.1}", stats.speed)),
        ];
        for (i, (label, value)) in facts.into_iter().enumerate() {
            let at = v2(708.0 + (i % 4) as f32 * 104.0, 40.0);
            pen.text(&value, at, stencil(38.0, rgb(PAPER)));
            pen.text(label, at + v2(0.0, 30.0), body(19.0, rgb(PAPER_EDGE)));
        }
    });
    let c = ctx.clone();
    button(ctx, &root, rect(1366.0, 874.0, 200.0, 70.0), "NO CARDS", PLAIN, move || {
        let id = me(&c.shared.borrow()).map(|m| m.id);
        if let Some(id) = id {
            c.act(Action::Range(Order::ResetCards(id)));
        }
    });
    let c = ctx.clone();
    let on = move || {
        let s = c.shared.borrow();
        let slots: Vec<_> = s.hud.iter().flat_map(|h| h.locals.iter().map(|l| l.slot)).collect();
        if !slots.is_empty() {
            c.act(Action::Seat(next(&slots, s.selected)));
        }
    };
    let c = ctx.clone();
    button_with(ctx, &root, rect(1580.0, 874.0, 206.0, 70.0), PLAIN, on, move |pen, size| {
        let s = c.shared.borrow();
        let Some(me) = me(&s) else { return };
        blob(pen, v2(36.0, size.y / 2.0), 18.0, me.look, Pose::default());
        pen.text("for", v2(62.0, 20.0), body(19.0, rgb(PAPER)).left());
        let style = label_style(23.0).left();
        pen.text_fit(&me.name, v2(62.0, 42.0), size.x - 74.0, style);
    });
    PageNode::new(root, &first)
}

/// Over the fight: how much damage one does, for everybody on the couch, and how to get back here.
pub fn readout(pen: &mut Pen, s: &Shared, range: &Setup) {
    let Some(hud) = &s.hud else { return };
    let locals: Vec<(PlayerId, usize)> = hud.locals.iter().map(|l| (l.id, l.slot)).collect();
    let n = locals.len();
    let w = 330.0;
    for (i, (id, _)) in locals.into_iter().enumerate() {
        let Some(entry) = hud.roster.get(&id) else { continue };
        let m = range.meters.get(&id).copied().unwrap_or_default();
        let r = rect(20.0, 160.0 + i as f32 * 142.0, w, 130.0);
        pen.glass(r, 22.0);
        let p = r.position;
        let color = if n > 1 { blob::player_color(entry.look) } else { rgb(PAPER) };
        pen.text(&format!("{:.0}", m.per_second), p + v2(20.0, 42.0), stencil(56.0, color).left());
        let w1 = pen.width(&format!("{:.0}", m.per_second), stencil(56.0, color));
        pen.text("damage a second", p + v2(30.0 + w1, 50.0), body(22.0, rgb(PAPER_EDGE)).left());
        for (k, (label, value)) in
            [("in all", m.total), ("hits", m.hits), ("best hit", m.best_hit as u32)]
                .into_iter()
                .enumerate()
        {
            let at = p + v2(20.0 + k as f32 * 102.0, 88.0);
            pen.text(&value.to_string(), at, stencil(29.0, rgb(PAPER)).left());
            pen.text(label, at + v2(0.0, 24.0), body(19.0, rgb(PAPER_EDGE)).left());
        }
    }
    // The same place says that one is about to be back.
    if n == 1 && hud.sidelined(&hud.locals[0]).is_some() {
        return;
    }
    let text = "cards, targets, maps";
    let style = body(24.0, rgb(PAPER)).left();
    let tw = pen.width(text, style);
    let r = rect(W / 2.0 - (tw + 100.0) / 2.0, H - 58.0, tw + 100.0, 44.0);
    pen.glass(r, 18.0);
    let slot = s.seats.first().map_or(0, |x| x.slot);
    key_cap(pen, r.position + v2(40.0, 21.0), s, s.kind_of(slot), Deed::Pause, 13.0);
    pen.text(text, r.position + v2(80.0, 22.0), style);
}
