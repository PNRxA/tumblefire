//! What the interface is printed on: boxes, panels, buttons, tabs, rows, bars. All of them are
//! [`Pen::cached`], so that drawing one costs a lookup and one draw call.

use super::*;
use crate::arena::brush::{Brush, darker, fade, lighter};
use crate::style::ink::{corners, dots, gnawed, stripes};
use crate::style::paper::{burst, scrap, seed_of, shadow, shifted, taped_corners};

fn local(size: V2) -> Rect2 {
    Rect2::new(size / -2.0, size)
}
/// Boxes thinner than this are cut, not torn: bars, dots, chips.
const TORN_FROM: f32 = 26.0;

/// How a control is being handled, each 0..=1.
#[derive(Clone, Copy, Default)]
pub struct Touch {
    pub hover: f32,
    pub press: f32,
    /// By keyboard or gamepad.
    pub focused: bool,
}

impl Pen {
    /// What [`Pen::round`] and [`Pen::boxed`] are made of: a scrap of paper in any colour, with an
    /// optional line along its edge.
    pub(super) fn sheet(&mut self, r: Rect2, fill: Option<Color>, border: Option<(f32, Color)>) {
        let small = r.size.x.min(r.size.y);
        if small <= 0.0 {
            return;
        }
        let bits = |c: Color| [c.r, c.g, c.b, c.a];
        let key = ("sheet", r.size, fill.map(bits), border.map(|(w, c)| (w, bits(c))));
        self.cached(&key, r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            let seed = seed_of(r.size);
            if small <= TORN_FROM {
                if let Some(c) = fill {
                    b.poly(&corners(r), c);
                }
                if let Some((w, c)) = border {
                    let w = w.min(3.0).min(small * 0.4);
                    b.stroke(&corners(r.grow(-w * 0.5)), w, c, true);
                }
                return;
            }
            let depth = (small * 0.07).min(4.0);
            if let Some(c) = fill {
                scrap(b, r, depth, seed, c);
            }
            if let Some((w, c)) = border {
                let edge = gnawed(&corners(r.grow(-w * 0.5)), depth * 0.75, 60.0, seed + 5);
                b.stroke(&edge, w, c, true);
            }
        });
    }

    /// The standard window: ink on torn paper, held by two strips of tape.
    pub fn panel(&mut self, r: Rect2, _radius: f32) {
        self.cached(&("panel", r.size), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            let seed = seed_of(r.size);
            scrap(b, shifted(r, v2(10.0, 13.0)), 6.0, seed + 9, fade(rgb(INK), 0.5));
            scrap(b, r.grow(5.0), 9.0, seed, rgb(PAPER));
            scrap(b, r.grow(-6.0), 5.0, seed + 3, rgb(PANEL));
            let foot = rect(12.0, r.size.y - 74.0, r.size.x - 24.0, 64.0);
            dots(b, foot, 11.0, rgb(0x343032), |_, y| y * 0.8);
            taped_corners(b, r);
        });
    }

    /// Backing for things on top of the arena: solid ink with a torn rim. In spite of its name,
    /// nothing shows through it.
    pub fn glass(&mut self, r: Rect2, _radius: f32) {
        self.glass_rim(r, rgb(PAPER), 2.5);
    }
    /// ... with a rim that says something. Only the local player gets a yellow one.
    pub fn glass_rim(&mut self, r: Rect2, rim: Color, width: f32) {
        self.cached(&("glass", r.size, [rim.r, rim.g, rim.b], width), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            scrap(b, r.grow(width), 5.0, seed_of(r.size) + 1, rim);
            scrap(b, r, 3.0, seed_of(r.size), rgb(INK));
        });
    }

    /// Bright paper for a few words in ink, with a hard shadow.
    pub fn note(&mut self, r: Rect2, color: Color) {
        self.cached(&("note", r.size, [color.r, color.g, color.b]), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            scrap(b, shifted(r, v2(5.0, 6.0)), 4.0, 4, rgb(INK));
            scrap(b, r, (r.size.y * 0.1).min(7.0), seed_of(r.size) + 5, color);
        });
    }

    /// The scrap with the title of a window, centred on `at`.
    pub fn title_tab(&mut self, title: &str, at: V2) {
        let style = display(48.0, rgb(INK));
        let w = self.width(title, style) + 90.0;
        self.at(at, -0.012, V2::ONE, |pen| {
            pen.note(rect(-w / 2.0, -42.0, w, 80.0), rgb(YELLOW));
            pen.text(title, v2(0.0, -3.0), style);
        });
    }

    /// The face of a button, centred on the origin: printed in one colour, dots coming in from
    /// the right, and a line below while it is chosen. Tall ones wear barrier stripes. Returns by
    /// how much the face has moved.
    pub fn button_face(&mut self, size: V2, color: Color, touch: Touch) -> V2 {
        let Touch { hover, press, focused } = touch;
        // Few enough steps to keep them all.
        let warm = (hover * 4.0).round() / 4.0;
        let at = v2(5.0 * press - 3.0 * hover, 6.0 * press - 3.0 * hover);
        let r = local(size);
        let seed = seed_of(size);
        let ink = rgb(INK);
        // Rims take less of small ones.
        let k = (size.y / 60.0).min(1.0);
        self.cached(&("button low", size), V2::ZERO, |b| {
            scrap(b, shifted(r, v2(8.0, 10.0) * k), 5.0 * k, seed + 1, ink);
        });
        self.cached(&("button", size, [color.r, color.g, color.b], warm), at, |b| {
            scrap(b, r.grow(3.0 * k), 7.0 * k, seed + 2, rgb(PAPER_WHITE));
            scrap(b, r.grow(-3.0 * k), 4.0 * k, seed + 3, ink);
            let plate = shifted(r.grow(-8.0 * k), v2(1.5, 1.0) * k);
            scrap(b, plate, 3.0 * k, seed + 4, mix(color, Color::WHITE, 0.14 * warm));
            let half = rect(plate.center().x, plate.position.y, plate.size.x / 2.0, plate.size.y);
            dots(b, half, 10.0 * k.max(0.7), darker(color, 0.55), |x, y| {
                (x * 0.75 + y * 0.35 - 0.25).max(0.0)
            });
            if size.y > 100.0 {
                let foot = rect(plate.position.x, plate.end().y - 13.0, plate.size.x, 11.0);
                stripes(b, &corners(foot), 13.0, ink);
            }
        });
        if focused || hover > 0.5 {
            self.underline(size.x * 0.94, at.y + size.y / 2.0 + 9.0, focused);
        }
        at
    }

    /// A swipe of yellow around `x` = 0: this one is chosen. Thicker, and moving, for those who
    /// cannot point at it.
    pub fn underline(&mut self, width: f32, y: f32, strong: bool) {
        let k = if strong { 1.0 + 0.03 * (time() * 6.0).sin() } else { 1.0 };
        let thick = if strong { 11.0 } else { 7.0 };
        self.at(v2(0.0, y), 0.0, v2(k, 1.0), |pen| {
            pen.cached(&("underline", width, thick), V2::ZERO, |b| {
                let (a, z) = (v2(-width / 2.0, 0.0), v2(width / 2.0, -5.0));
                b.taper(a, z, thick + 5.0, thick * 0.55 + 5.0, rgb(INK));
                b.taper(a, z, thick, thick * 0.55, rgb(YELLOW));
            });
        });
    }

    /// Around anything that has the focus of keyboard or gamepad.
    pub fn focus_ring(&mut self, r: Rect2) {
        let grow = 5.0 + 1.5 * (time() * 6.0).sin();
        let r = r.grow(grow);
        for (w, c) in [(9.0, INK), (5.0, YELLOW)] {
            let mut b = Brush::default();
            b.stroke(&corners(r), w, rgb(c), true);
            self.mesh(&b);
        }
    }

    /// One of several leaves; the open one is bright paper with ink on it.
    pub fn tab(&mut self, r: Rect2, title: &str, open: bool, touch: Touch) {
        let fill = if open { rgb(YELLOW) } else { mix(rgb(NIGHT), rgb(GREY), touch.hover * 0.7) };
        if open {
            self.note(r, fill);
        } else {
            self.sheet(r, Some(fill), None);
        }
        if touch.focused {
            self.focus_ring(r);
        }
        let ink = if open { rgb(INK) } else { mix(rgb(QUIET), rgb(PAPER), touch.hover) };
        let style = display((r.size.y * 0.44).min(40.0), ink);
        self.text_fit(title, r.center(), r.size.x - 20.0, style);
    }

    /// A line of a list or table. `own` marks that of the local player.
    pub fn list_row(&mut self, r: Rect2, own: bool, touch: Touch) {
        let fill = if own { rgb(OWN_ROW) } else { mix(rgb(NIGHT), rgb(GREY), touch.hover * 0.5) };
        self.sheet(r, Some(fill), own.then(|| (3.0, rgb(YELLOW))));
        if touch.focused {
            self.focus_ring(r);
        }
    }

    /// Health, time, progress: `share` of a bar with a paper rim, in `parts`.
    pub fn progress(&mut self, r: Rect2, share: f32, color: Color, parts: u32) {
        self.cached(&("bar", r.size), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            b.poly(&corners(r.grow(3.0)), rgb(INK));
            b.poly(&corners(r), rgb(PAPER_EDGE));
            b.poly(&corners(r.grow(-2.5)), rgb(NIGHT));
        });
        let inner = r.grow(-3.5);
        let w = inner.size.x * clamp01(share);
        if w > 0.5 {
            self.fill(Rect2::new(inner.position, v2(w, inner.size.y)), color);
        }
        for i in 1..parts {
            let x = inner.position.x + inner.size.x * i as f32 / parts as f32;
            self.fill(rect(x - 1.5, inner.position.y, 3.0, inner.size.y), rgb(INK));
        }
    }

    /// Explains what is in `near`, next to it and within the screen. `key` does the same and may
    /// be empty, like `text`.
    pub fn tooltip(&mut self, near: Rect2, title: &str, text: &str, key: &str) {
        let (large, small) = (display(23.0, rgb(INK)).left(), body(20.0, rgb(INK)).left());
        let lines = if text.is_empty() { vec![] } else { self.wrap(text, 300.0, small) };
        let stamp = display(17.0, rgb(INK));
        let key_w = if key.is_empty() { 0.0 } else { self.width(key, stamp) + 18.0 };
        let widest = lines.iter().map(|l| self.width(l, small)).fold(0.0, f32::max);
        let gap = if key_w > 0.0 { 14.0 } else { 0.0 };
        let w = widest.max(self.width(title, large) + gap + key_w) + 36.0;
        let h = 46.0 + lines.len() as f32 * 24.0 + if lines.is_empty() { 0.0 } else { 6.0 };
        // To the side of what is on the left, below what is at the top, else to the left.
        let a = near;
        let mut p = if a.position.x < 330.0 {
            v2(a.position.x + a.size.x + 14.0, a.position.y)
        } else if a.position.y < 120.0 {
            v2(a.position.x + a.size.x / 2.0 - w / 2.0, a.position.y + a.size.y + 18.0)
        } else {
            v2(a.position.x - w - 14.0, a.position.y)
        };
        p = v2(p.x.clamp(8.0, W - w - 8.0), p.y.clamp(8.0, H - h - 8.0));
        let r = Rect2::new(p, v2(w, h));
        self.note(r, rgb(PAPER));
        self.text(title, p + v2(18.0, 24.0), large);
        if key_w > 0.0 {
            let k = rect(p.x + w - 14.0 - key_w, p.y + 11.0, key_w, 26.0);
            self.round(k, 8.0, rgb(YELLOW));
            self.text(key, k.position + k.size / 2.0, stamp);
        }
        for (i, line) in lines.iter().enumerate() {
            self.text(line, p + v2(18.0, 54.0 + i as f32 * 24.0), small);
        }
    }

    /// A strip that comes in from the side, with a tab in the colour of what it is about.
    pub fn toast(&mut self, r: Rect2, color: Color) {
        self.glass(r, 0.0);
        self.fill(rect(r.position.x + 3.0, r.position.y + 5.0, 6.0, r.size.y - 10.0), color);
    }

    /// Darkens everything, for a question or a page on top of it.
    pub fn shade(&mut self, alpha: f32) {
        self.fill(rect(0.0, 0.0, W, H), rgb(SHADE).with_alpha(alpha));
    }

    /// "x2" and the like, in a yellow burst.
    pub fn burst(&mut self, text: &str, at: V2, r: f32) {
        self.cached(&("burst", r), at, |b| burst_of(b, r));
        self.text_fit(text, at, r * 1.3, display(r * 0.74, rgb(INK)));
    }

    /// The hard shadow of a sheet that is lifted by `lift` pixels.
    pub fn sheet_shadow(&mut self, r: Rect2, lift: f32) {
        let lift = lift.round();
        self.cached(&("shadow", r.size, lift), r.position, |b| {
            shadow(b, Rect2::new(V2::ZERO, r.size), lift, seed_of(r.size));
        });
    }

    /// The background of somebody's portrait: dots on their colour.
    pub fn portrait_plate(&mut self, r: Rect2, color: Color) {
        self.cached(&("plate", r.size, [color.r, color.g, color.b]), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            scrap(b, r, 4.0, seed_of(r.size) + 2, darker(color, 0.35));
            dots(b, r.grow(-3.0), 9.0, darker(color, 0.75), |_, y| y * 0.7);
        });
    }
}

fn burst_of(b: &mut Brush, r: f32) {
    burst(b, V2::ZERO, r, 12, 0.1, lighter(rgb(YELLOW), 0.12));
}
