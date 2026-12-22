//! What is kept about people's games, and what to do with it.

use super::kit::*;
use super::pages::{PageNode, page, window};
use super::{Action, Ctx};
use godot::classes::Control;
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Seconds in which a second press counts as "yes, really".
const SURE: f32 = 4.0;

/// A button that has to be pressed twice.
fn careful(
    ctx: &Ctx,
    root: &Gd<Control>,
    r: Rect2,
    label: &'static str,
    color: u32,
    action: Action,
) {
    let asked = Rc::new(Cell::new(-100.0f32));
    let (a, c) = (asked.clone(), ctx.clone());
    let press = move || {
        if time() - a.get() < SURE {
            a.set(-100.0);
            c.act(action.clone());
        } else {
            a.set(time());
        }
    };
    button_with(ctx, root, r, color, press, move |pen, size| {
        let text = if time() - asked.get() < SURE { "PRESS AGAIN TO DO IT" } else { label };
        pen.text_fit(text, size / 2.0, size.x - 30.0, label_style(size.y * 0.4));
    });
}

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(460.0, 170.0, 1000.0, 740.0);
    window(ctx, &root, frame, "STATS AND UNLOCKS");
    let (x, w) = (520.0, 880.0);
    let c = ctx.clone();
    sketch(ctx, &root, rect(x, 220.0, w, 620.0), move |pen| {
        let s = c.shared.borrow();
        // Three lines of a form: what is shown, what is kept, and what can be thrown away.
        for (y, h) in [(18.0, 64.0), (102.0, 196.0), (330.0, 180.0)] {
            pen.slip(rect(-24.0, y, w + 48.0, h));
        }
        let style = body(25.0, rgb(INK)).left();
        let text = "Show cards in the codex that you have not been offered yet";
        pen.text(text, v2(0.0, 49.0), body(28.0, rgb(INK)).left());
        for (y, text) in [
            (128.0, "Everybody on this couch has stats and unlocks of their own. They are kept"),
            (158.0, "on this machine and nowhere else."),
        ] {
            pen.text(text, v2(0.0, y), style);
        }
        let who = &s.settings.profiles[s.selected].name;
        let text = format!("Starting over concerns {who} only. What has been unlocked stays.");
        pen.text_fit(&text, v2(0.0, 366.0), w, style);
        if !s.extra.notice.is_empty() {
            let words = body(23.0, rgb(YELLOW));
            pen.paragraph(&s.extra.notice, v2(w / 2.0, 558.0), w - 40.0, words);
        }
    });
    let on = ctx.shared.borrow().settings.reveal_cards;
    let c = ctx.clone();
    let first = toggle(ctx, &root, rect(x + w - 104.0, 247.0, 104.0, 44.0), on, move |v| {
        c.shared.borrow_mut().settings.reveal_cards = v;
        c.act(Action::SettingsChanged);
    });
    let half = (w - 24.0) / 2.0;
    let c = ctx.clone();
    button(ctx, &root, rect(x, 420.0, half, 76.0), "SAVE A COPY", BLUE, move || {
        c.act(Action::ExportStats);
    });
    let r = rect(x + half + 24.0, 420.0, half, 76.0);
    careful(ctx, &root, r, "LOAD THAT COPY", BLUE, Action::ImportStats);
    careful(ctx, &root, rect(x, 616.0, w, 76.0), "START OVER", RED, Action::ResetStats);
    let c = ctx.clone();
    button(ctx, &root, rect(x + half / 2.0, 822.0, half + 24.0, 72.0), "DONE", GO, move || {
        c.act(Action::Back)
    });
    let mut node = PageNode::new(root, &first);
    let c = ctx.clone();
    node.refresh = Box::new(move || c.shared.borrow_mut().extra.notice.clear());
    node
}
