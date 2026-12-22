//! Widgets for the editor's panels. They are not nodes: whoever draws a button learns on the spot
//! whether it was clicked. That suits panels whose contents change all the time.

use crate::ui::kit::*;
use godot::prelude::*;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

pub type Id = u64;
pub fn id(what: impl Hash) -> Id {
    let mut h = DefaultHasher::new();
    what.hash(&mut h);
    h.finish()
}

/// What the player does with a widget.
#[derive(Clone, Copy, Debug, Default)]
pub struct Act {
    pub hot: bool,
    pub held: bool,
    pub pressed: bool,
    pub clicked: bool,
    /// Eased.
    pub hover: f32,
    pub press: f32,
}

struct Tip {
    id: Id,
    title: String,
    text: String,
    key: String,
    at: Rect2,
}

#[derive(Default)]
pub struct Im {
    pub mouse: V2,
    down: bool,
    presses: Vec<V2>,
    releases: Vec<V2>,
    /// Steps of the wheel, positive for down.
    pub wheel: f32,
    /// The widget that is being held.
    active: Option<Id>,
    anim: HashMap<Id, (f32, f32)>,
    /// Where panels are, as of the last frame; the map does not get clicks there.
    blocks: Vec<Rect2>,
    next_blocks: Vec<Rect2>,
    /// Off while something else is on top.
    pub enabled: bool,
    tip: Option<Tip>,
    tip_age: f32,
    pub sounds: Vec<&'static str>,
    /// Mouse and value when scrubbing began, and whether that has moved.
    scrub: Option<(f32, f32, bool)>,
}

impl Im {
    // ------------------------------------------------------------ input

    pub fn moved(&mut self, at: V2) {
        self.mouse = at;
    }
    pub fn button(&mut self, at: V2, down: bool) {
        self.mouse = at;
        self.down = down;
        if down { &mut self.presses } else { &mut self.releases }.push(at);
    }
    /// Whether there is a panel.
    pub fn covers(&self, at: V2) -> bool {
        self.blocks.iter().any(|r| r.contains_point(at))
    }
    pub fn holds(&self) -> bool {
        self.active.is_some()
    }

    // ------------------------------------------------------------ frame

    pub fn begin(&mut self) {
        self.next_blocks.clear();
        self.enabled = true;
        self.tip = self.tip.take().filter(|t| t.at.contains_point(self.mouse));
        if self.down {
            self.tip = None;
        }
    }
    /// Something opens on top.
    pub fn no_tip(&mut self) {
        self.tip = None;
    }
    /// Draws the tooltip on top of everything.
    pub fn end(&mut self, pen: &mut Pen) {
        self.presses.clear();
        self.releases.clear();
        self.wheel = 0.0;
        if !self.down {
            self.active = None;
            self.scrub = None;
        }
        std::mem::swap(&mut self.blocks, &mut self.next_blocks);
        self.tip_age = if self.tip.is_some() && !self.down { self.tip_age + dt() } else { 0.0 };
        if self.tip_age > 0.35
            && let Some(t) = &self.tip
        {
            let alpha = smooth((self.tip_age - 0.35) / 0.12);
            pen.faded(alpha, |pen| draw_tip(pen, t));
        }
    }

    /// The map underneath does not react there.
    pub fn block(&mut self, r: Rect2) {
        self.next_blocks.push(r);
    }

    pub fn act(&mut self, id: Id, r: Rect2) -> Act {
        self.act_if(id, r, true)
    }
    pub fn act_if(&mut self, id: Id, r: Rect2, enabled: bool) -> Act {
        let on = enabled && self.enabled;
        let mut out = Act::default();
        if on && self.presses.iter().any(|p| r.contains_point(*p)) {
            self.active = Some(id);
            out.pressed = true;
        }
        let mine = self.active == Some(id);
        out.held = mine;
        if mine && let Some(p) = self.releases.first() {
            out.clicked = on && r.contains_point(*p);
        }
        out.hot = on && r.contains_point(self.mouse) && (self.active.is_none() || mine);
        let a = self.anim.entry(id).or_default();
        ease_to(&mut a.0, out.hot as u8 as f32, 18.0);
        if out.pressed {
            a.1 = 1.0;
        } else {
            ease_to(&mut a.1, (mine && out.hot) as u8 as f32, 16.0);
        }
        (out.hover, out.press) = *a;
        if out.clicked {
            self.sounds.push("ui_click");
        }
        out
    }

    /// Explains what is under the mouse.
    pub fn explain(&mut self, id: Id, r: Rect2, title: &str, text: &str, key: &str) {
        if self.enabled && r.contains_point(self.mouse) {
            if self.tip.as_ref().is_none_or(|t| t.id != id) {
                // Along a row of buttons there is no need to wait again.
                self.tip_age = if self.tip_age > 0.35 { 0.4 } else { 0.0 };
            }
            let (title, text, key) = (title.into(), text.into(), key.into());
            self.tip = Some(Tip { id, title, text, key, at: r });
        }
    }

    // ------------------------------------------------------------ widgets

    /// The toy button, with contents drawn by `face` around the middle. `on`: stays down.
    #[allow(clippy::too_many_arguments)]
    pub fn toy(
        &mut self,
        pen: &mut Pen,
        id: Id,
        r: Rect2,
        color: u32,
        enabled: bool,
        on: bool,
        face: impl FnOnce(&mut Pen, V2),
    ) -> bool {
        let act = self.act_if(id, r, enabled);
        let color = if enabled { color } else { GREY };
        let base = rgb(color);
        let radius = (r.size.y * 0.3).min(22.0);
        let depth = (r.size.y * 0.1).clamp(4.0, 8.0);
        let press = if on { 0.75 } else { act.press };
        let low = Rect2::new(r.position + v2(0.0, depth), r.size);
        pen.round(low, radius, base.darkened(0.45));
        let top = Rect2::new(r.position + v2(0.0, depth * press - 2.0 * act.hover), r.size);
        pen.round(top, radius, mix(base, base.lightened(0.18), act.hover));
        let sheen =
            Rect2::new(top.position + v2(radius * 0.6, 4.0), v2(r.size.x - radius * 1.2, 3.0));
        pen.round(sheen, 1.5, Color::WHITE.with_alpha(0.3));
        let fade = if enabled { 1.0 } else { 0.55 };
        pen.faded(fade, |pen| face(pen, top.position + top.size / 2.0));
        act.clicked
    }

    pub fn text_button(
        &mut self,
        pen: &mut Pen,
        id: Id,
        r: Rect2,
        color: u32,
        enabled: bool,
        label: &str,
    ) -> bool {
        self.toy(pen, id, r, color, enabled, false, |pen, c| {
            let style = display(r.size.y * 0.42, rgb(CREAM));
            let style = style.outline(3.0).outline_color(rgb(INK).with_alpha(0.35));
            pen.text_fit(label, c, r.size.x - 24.0, style);
        })
    }

    /// Small switch for a row of the property sheet.
    pub fn switch(&mut self, pen: &mut Pen, id: Id, r: Rect2, on: Option<bool>) -> bool {
        let act = self.act(id, r);
        let state = on.map_or(0.5, |on| on as u8 as f32);
        let slot = id ^ 0x5157;
        let shown = self.anim.entry(slot).or_insert((state, 0.0));
        ease_to(&mut shown.0, state, 20.0);
        let k = shown.0;
        let base = mix(rgb(INK), rgb(GREEN), k);
        pen.round(r, r.size.y / 2.0, mix(base, base.lightened(0.15), act.hover));
        let radius = r.size.y / 2.0;
        let x = r.position.x + radius + k * (r.size.x - 2.0 * radius);
        let y = r.position.y + radius;
        pen.circle(v2(x, y + 2.0), radius - 4.0, rgb(INK).with_alpha(0.5));
        pen.circle(v2(x, y), radius - 4.0, rgb(CREAM));
        if on.is_none() {
            pen.text("–", v2(x, y), display(20.0, rgb(INK)));
        }
        act.clicked
    }

    /// One of several names next to each other. Returns the one that was clicked.
    pub fn choice(
        &mut self,
        pen: &mut Pen,
        id: Id,
        r: Rect2,
        names: &[&str],
        chosen: Option<usize>,
    ) -> Option<usize> {
        pen.round(r, 13.0, rgb(INK));
        let w = r.size.x / names.len() as f32;
        let mut out = None;
        for (i, name) in names.iter().enumerate() {
            let cell = rect(r.position.x + w * i as f32, r.position.y, w, r.size.y);
            let act = self.act(id.wrapping_add(i as u64 + 1), cell);
            let on = chosen == Some(i);
            let inner = cell.grow(-3.0);
            if on {
                pen.round(inner, 10.0, rgb(ORANGE));
            } else if act.hover > 0.02 {
                pen.round(inner, 10.0, rgb(PANEL_HI).with_alpha(act.hover));
            }
            let color = if on { rgb(CREAM) } else { rgb(LILAC) };
            let middle = cell.position + cell.size / 2.0;
            pen.text_fit(name, middle, w - 10.0, display(19.0, color));
            if act.clicked && !on {
                out = Some(i);
            }
        }
        out
    }

    /// A number: drag it sideways to change it, click it to type one, or use the arrows.
    /// `None` is several different ones.
    pub fn number(
        &mut self,
        pen: &mut Pen,
        id: Id,
        r: Rect2,
        value: Option<f32>,
        range: (f32, f32, f32),
        unit: &str,
    ) -> Number {
        let (min, max, step) = range;
        let mut out = Number::None;
        let arrow = 24.0;
        let ends = [
            (-1.0, rect(r.position.x, r.position.y, arrow, r.size.y)),
            (1.0, rect(r.position.x + r.size.x - arrow, r.position.y, arrow, r.size.y)),
        ];
        let whole = self.enabled && r.contains_point(self.mouse) && self.active.is_none();
        let act = self.act(id, r.grow_individual(-arrow, 0.0, -arrow, 0.0));
        pen.round(r, 12.0, mix(rgb(INK), rgb(NIGHT), act.hover * 0.7));
        if act.held {
            pen.round_line(r, 12.0, 3.0, rgb(YELLOW));
        }
        let now = value.unwrap_or(min.max(0.0).min(max));
        if act.pressed {
            self.scrub = Some((self.mouse.x, now, false));
        }
        if act.held
            && let Some((from, start, moved)) = &mut self.scrub
        {
            let by = self.mouse.x - *from;
            if by.abs() > 4.0 {
                *moved = true;
            }
            if *moved {
                // Further away goes faster.
                let steps = by / 5.0 * (1.0 + (by.abs() / 150.0).powi(2));
                let v = ((*start / step + steps).round() * step).clamp(min, max);
                if value != Some(v) {
                    out = Number::Set(v);
                }
            } else if act.clicked {
                out = Number::Type;
            }
        }
        for (i, (dir, cell)) in ends.into_iter().enumerate() {
            let a = self.act(id.wrapping_add(1 + i as u64), cell);
            let alpha = if whole || a.held { 0.55 + 0.45 * a.hover } else { 0.0 };
            if alpha > 0.0 {
                let c = cell.position + cell.size / 2.0;
                let tip = c + v2(5.0 * dir, 0.0);
                let back = v2(c.x - 4.0 * dir, c.y);
                pen.poly(
                    &[tip, back + v2(0.0, -7.0), back + v2(0.0, 7.0)],
                    rgb(YELLOW).with_alpha(alpha),
                );
            }
            if a.clicked {
                let next = if dir > 0.0 {
                    (now / step + 0.01).floor() + 1.0
                } else {
                    (now / step - 0.01).ceil() - 1.0
                };
                out = Number::Set((next * step).clamp(min, max));
            }
        }
        let text = match value {
            Some(v) => format!("{}{}", plain(v), if unit == "°" { "°" } else { "" }),
            None => "mixed".into(),
        };
        let middle = r.position + r.size / 2.0;
        let unit = if unit == "°" || value.is_none() { "" } else { unit };
        let style = display(21.0, if value.is_some() { rgb(CREAM) } else { rgb(GREY) });
        let small = body(15.0, rgb(GREY));
        let gap = if unit.is_empty() { 0.0 } else { 5.0 };
        let (a, b) = (pen.width(&text, style), pen.width(unit, small));
        let k = ((r.size.x - 2.0 * arrow + 6.0) / (a + b + gap)).min(1.0);
        let left = middle.x - (a + b + gap) * k / 2.0;
        pen.text(&text, v2(left, middle.y), Text { size: style.size * k, ..style }.left());
        pen.text(
            unit,
            v2(left + (a + gap) * k, middle.y + 2.0),
            Text { size: small.size * k, ..small }.left(),
        );
        out
    }
}

/// What happened to a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    None,
    Set(f32),
    /// The player wants to type.
    Type,
}

/// Without needless digits.
pub fn plain(v: f32) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn draw_tip(pen: &mut Pen, t: &Tip) {
    let (title, text) = (display(23.0, rgb(CREAM)).left(), body(19.0, rgb(LILAC)).left());
    let lines = if t.text.is_empty() { vec![] } else { pen.wrap(&t.text, 300.0, text) };
    let key = display(17.0, rgb(INK));
    let key_w = if t.key.is_empty() { 0.0 } else { pen.width(&t.key, key) + 18.0 };
    let widest = lines.iter().map(|l| pen.width(l, text)).fold(0.0, f32::max);
    let gap = if key_w > 0.0 { 14.0 } else { 0.0 };
    let w = widest.max(pen.width(&t.title, title) + gap + key_w) + 36.0;
    let h = 46.0 + lines.len() as f32 * 24.0 + if lines.is_empty() { 0.0 } else { 6.0 };
    // To the side of what is on the left, below what is at the top, else to the left.
    let a = t.at;
    let mut p = if a.position.x < 330.0 {
        v2(a.position.x + a.size.x + 14.0, a.position.y)
    } else if a.position.y < 120.0 {
        v2(a.position.x + a.size.x / 2.0 - w / 2.0, a.position.y + a.size.y + 18.0)
    } else {
        v2(a.position.x - w - 14.0, a.position.y)
    };
    p = v2(p.x.clamp(8.0, W - w - 8.0), p.y.clamp(8.0, H - h - 8.0));
    let r = Rect2::new(p, v2(w, h));
    let shadow = Some((14.0, v2(0.0, 6.0), Color::BLACK.with_alpha(0.35)));
    pen.boxed(r, 16.0, Some(rgb(INK)), Some((3.0, rgb(PANEL_HI))), shadow);
    pen.text(&t.title, p + v2(18.0, 24.0), title);
    if key_w > 0.0 {
        let k = rect(p.x + w - 14.0 - key_w, p.y + 11.0, key_w, 26.0);
        pen.round(k, 8.0, rgb(YELLOW));
        pen.text(&t.key, k.position + k.size / 2.0, key);
    }
    for (i, line) in lines.iter().enumerate() {
        pen.text(line, p + v2(18.0, 54.0 + i as f32 * 24.0), text);
    }
}
