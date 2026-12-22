//! A row of tabs, for the mouse, the arrow keys and the shoulder buttons.

use super::extra::Extra;
use super::kit::*;
use super::{Action, Ctx, Shared};
use godot::classes::{Button, Control};
use godot::prelude::*;

/// Where a page keeps which tab is open.
pub type Which = fn(&mut Extra) -> &mut usize;

pub struct Tabs {
    pub buttons: Vec<Gd<Button>>,
}

fn show(s: &mut Shared, which: Which, to: usize) {
    *which(&mut s.extra) = to;
    s.extra.trying = None;
}

pub fn tabs(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    titles: &'static [&'static str],
    which: Which,
) -> Tabs {
    let (n, gap) = (titles.len(), 10.0);
    // Space for the shoulder buttons at both ends.
    let side = 58.0;
    let w = (r.size.x - 2.0 * side + gap) / n as f32 - gap;
    let mut buttons = vec![];
    for (i, title) in titles.iter().enumerate() {
        let x = r.position.x + side + i as f32 * (w + gap);
        let c = ctx.clone();
        let at = rect(x, r.position.y, w, r.size.y);
        let b = bare_button(ctx, parent, at, ("ui_hover", "ui_click"), move || {
            show(&mut c.shared.borrow_mut(), which, i);
        });
        let (me, c) = (b.clone(), ctx.clone());
        let (mut hover, mut open) = (0.0, 0.0);
        drawn(ctx, &b, move |pen| {
            let on = *which(&mut c.shared.borrow_mut().extra) == i;
            ease_to(&mut hover, (me.is_hovered() || focused(&me)) as u8 as f32, 18.0);
            ease_to(&mut open, on as u8 as f32, 18.0);
            let all = Rect2::new(V2::ZERO, me.get_size());
            let bg = mix(mix(rgb(NIGHT), rgb(PANEL_HI), hover), rgb(0x9a5fe0), open);
            pen.round(rect(0.0, 0.0, all.size.x, all.size.y + 5.0), 18.0, bg.darkened(0.4));
            pen.round(all, 18.0, bg);
            if focused(&me) {
                pen.round_line(all.grow(6.0), 23.0, 4.0, rgb(YELLOW));
            }
            let ink = mix(rgb(LILAC), rgb(CREAM), open.max(hover));
            let style = display(all.size.y * 0.42, ink);
            pen.text_fit(title, all.size / 2.0, all.size.x - 20.0, style);
        });
        buttons.push(b);
    }
    let c = ctx.clone();
    sketch(ctx, parent, r, move |pen| {
        let mut s = c.shared.borrow_mut();
        let turn = std::mem::take(&mut s.extra.turn);
        if turn != 0 {
            let to = (*which(&mut s.extra) as i32 + turn).rem_euclid(n as i32);
            show(&mut s, which, to as usize);
            c.act(Action::Sound("ui_click"));
        }
        let pads = s.seats.iter().any(|x| matches!(x.device, crate::couch::Device::Pad(_)));
        if !pads {
            return;
        }
        for (x, name) in [(24.0, "LB"), (r.size.x - 24.0, "RB")] {
            let cap = rect(x - 24.0, r.size.y / 2.0 - 16.0, 48.0, 32.0);
            pen.round(cap, 10.0, rgb(INK));
            pen.round_line(cap, 10.0, 3.0, rgb(LILAC));
            pen.text(name, cap.center(), display(18.0, rgb(CREAM)));
        }
    });
    Tabs { buttons }
}

/// A button that goes round a few choices, showing the current one.
pub fn cycle(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    label: &'static str,
    value: impl Fn(&Shared) -> String + 'static,
    next: impl FnMut() + 'static,
) -> Gd<Button> {
    let c = ctx.clone();
    button_with(ctx, parent, r, PANEL_HI, next, move |pen, size| {
        let value = value(&c.shared.borrow());
        pen.text(label, v2(18.0, size.y * 0.28), body(size.y * 0.25, rgb(LILAC)).left());
        let style = display(size.y * 0.36, rgb(CREAM)).left();
        pen.text_fit(&value, v2(18.0, size.y * 0.66), size.x - 32.0, style);
    })
}
