//! What the interface is printed on: boxes, panels, buttons, tabs, rows, bars. All of them are
//! [`Pen::cached`], so that drawing one costs a lookup and one draw call.

use super::*;
use crate::arena::brush::{Brush, darker, fade, lighter};
use crate::style::colors::{TAPE, lettering_on};
use crate::style::ink::{corners, dots, gnawed, scrawl, stripes};
use crate::style::paper::{burst, scrap, seed_of, shadow, shifted, tape_strip, taped_corners};
use crate::ui::icons::glyph;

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
        let fill =
            if open { rgb(YELLOW) } else { mix(rgb(PANEL_HI), rgb(GREY), touch.hover * 0.7) };
        if open {
            self.note(r, fill);
        } else {
            self.sheet(r, Some(fill), None);
        }
        if touch.focused {
            self.focus_ring(r);
        }
        let ink = if open { rgb(INK) } else { mix(rgb(PAPER_EDGE), rgb(PAPER), touch.hover) };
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

/// How a small control or a bill is at the moment.
#[derive(Clone, Copy, Default)]
pub struct Hold {
    /// Chosen, switched on.
    pub lit: bool,
    /// Under the mouse, or focused.
    pub hot: bool,
    pub pressed: bool,
    /// Cannot be used.
    pub off: bool,
}

/// Small controls, bills to choose from, and what is written, stamped or stuck on them.
impl Pen {
    /// The face of a small control: a scrap that can be pushed down. Chosen ones are yellow
    /// paper. Returns the colour to write on it with and by how much it has moved.
    pub fn slab(&mut self, r: Rect2, hold: Hold) -> (Color, V2) {
        let Hold { lit, hot, pressed, off } = hold;
        let (hot, pressed) = (hot && !off, pressed && !off);
        let by = match (pressed, hot) {
            (true, _) => v2(3.0, 4.0),
            (_, true) => v2(-1.0, -2.0),
            _ => V2::ZERO,
        };
        self.cached(&("slab", r.size, lit, hot, pressed, off), r.position, |b| {
            let r = rect(0.0, 0.0, r.size.x - 3.0, r.size.y - 4.0);
            let seed = seed_of(r.size);
            let depth = (r.size.y * 0.05).clamp(1.5, 3.0);
            let fill = match (lit, off) {
                (true, false) => rgb(if hot { 0xffd45a } else { YELLOW }),
                (true, true) => rgb(0xbfa66a),
                (_, true) => rgb(0x353133),
                _ => rgb(if hot { 0x7a736c } else { DIM }),
            };
            if !off {
                scrap(b, shifted(r, v2(4.0, 5.0)), depth, seed + 1, rgb(0x0b090b));
            }
            let r = shifted(r, by);
            let rim = if off { rgb(PANEL_HI) } else { rgb(PAPER_EDGE) };
            scrap(b, r, depth, seed, rim);
            let face = r.grow(-2.5);
            scrap(b, face, depth * 0.7, seed + 2, fill);
            if !off && r.size.y > 30.0 {
                let low = rect(r.size.x * 0.4, 0.0, r.size.x * 0.6 - 3.0, r.size.y - 3.0);
                dots(b, shifted(low, by), 8.0, darker(fill, 0.16), |x, y| x * 0.5 + y * 0.4 - 0.4);
            }
        });
        let ink = match (lit, off) {
            (true, _) => INK,
            (_, true) => 0x97908a,
            _ => PAPER_WHITE,
        };
        (rgb(ink), by)
    }

    /// A slab with a word on it.
    pub fn slab_text(&mut self, r: Rect2, hold: Hold, text: &str, size: f32) {
        let (ink, by) = self.slab(r, hold);
        let at = r.center() + by - v2(1.5, 2.0);
        self.text_fit(text, at, r.size.x - 16.0, display(size, ink));
    }

    /// A bill that can be chosen: plain paper with a print in `color` coming in from the lower
    /// right, or yellow and taped to the wall once it is chosen. What is off is printed on grey.
    pub fn bill(&mut self, r: Rect2, color: Color, hold: Hold) -> V2 {
        let Hold { lit, hot, pressed, off } = hold;
        let (hot, pressed) = (hot && !off, pressed && !off);
        let by = match (pressed, hot) {
            (true, _) => v2(3.0, 4.0),
            (_, true) => v2(-2.0, -4.0),
            _ => V2::ZERO,
        };
        let bits = [color.r, color.g, color.b];
        self.cached(&("bill", r.size, bits, lit, hot, pressed, off), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            let seed = seed_of(r.size) + (color.r * 90.0 + color.b * 40.0) as u32;
            let depth = (r.size.y * 0.04).clamp(2.5, 5.0);
            let lift = if hot { 10.0 } else { 6.0 };
            scrap(b, shifted(r, v2(lift * 0.75, lift)), depth, seed + 9, rgb(0x0b090b));
            let r = shifted(r, by);
            let paper = match (lit, off) {
                (true, _) => rgb(YELLOW),
                (_, true) => rgb(0xaea696),
                _ => rgb(if hot { 0xfffaec } else { 0xe4dbc6 }),
            };
            if lit {
                scrap(b, r.grow(4.0), depth, seed + 1, rgb(PAPER_WHITE));
            }
            scrap(b, r, depth, seed, paper);
            if !off {
                let half = r.grow(-5.0);
                let from = if lit { 0.55 } else { 0.5 };
                dots(b, half, 11.0, mix(paper, color, if lit { 0.4 } else { 0.5 }), |x, y| {
                    (x * 0.75 + y * 0.6 - from - 0.35).max(0.0)
                });
            }
            if lit {
                let at = v2(r.center().x, r.position.y + 1.0);
                tape_strip(b, at, 74.0, -0.05, fade(rgb(TAPE), 0.9));
            }
        });
        by
    }

    /// A strip of plain paper to write on in ink, with controls stuck on it: a line of a form.
    pub fn slip(&mut self, r: Rect2) {
        self.cached(&("slip of a form", r.size), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            let seed = seed_of(r.size) + 11;
            scrap(b, shifted(r, v2(4.0, 5.0)), 3.0, seed + 1, rgb(0x0b090b));
            scrap(b, r, 3.5, seed, rgb(SLIP));
            let half = rect(r.size.x * 0.45, 5.0, r.size.x * 0.55 - 6.0, r.size.y - 9.0);
            dots(b, half, 9.0, darker(rgb(SLIP), 0.17), |x, y| (x * 0.8 + y * 0.2 - 0.45).max(0.0));
        });
    }

    /// A panel that stands next to the work: ink with a thin rim of paper, without tape.
    pub fn board(&mut self, r: Rect2) {
        self.cached(&("board", r.size), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            let seed = seed_of(r.size);
            scrap(b, shifted(r, v2(6.0, 8.0)), 5.0, seed + 9, rgb(0x0b090b));
            scrap(b, r.grow(2.5), 6.0, seed, rgb(PAPER_EDGE));
            scrap(b, r, 3.0, seed + 3, rgb(PANEL));
            let foot = rect(8.0, r.size.y - 60.0, r.size.x - 16.0, 54.0);
            dots(b, foot, 10.0, rgb(0x302c2e), |_, y| y * 0.8);
        });
    }

    /// A strip across the top of the screen, `h` high, torn along its lower edge.
    pub fn header(&mut self, h: f32) {
        self.cached(&("header", h), V2::ZERO, |b| {
            scrap(b, rect(-10.0, -10.0, W + 20.0, h + 13.0), 3.0, 5, rgb(INK));
            scrap(b, rect(-10.0, -10.0, W + 20.0, h + 9.0), 4.0, 6, rgb(PAPER_EDGE));
            scrap(b, rect(-10.0, -10.0, W + 20.0, h + 5.0), 3.0, 7, rgb(PANEL));
        });
    }

    /// Something to put things into: darker than the panel around it, with a cut edge.
    pub fn well(&mut self, r: Rect2) {
        self.cached(&("well", r.size), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            let seed = seed_of(r.size);
            scrap(b, r, 3.0, seed, rgb(PANEL_HI));
            scrap(b, r.grow(-2.0), 3.0, seed + 1, rgb(NIGHT));
            let foot = rect(8.0, r.size.y * 0.5, r.size.x - 16.0, r.size.y * 0.5 - 6.0);
            dots(b, foot, 9.0, rgb(0x353032), |x, y| (y * 0.7 + x * 0.3 - 0.35).max(0.0));
        });
    }

    /// A strip of paper with a word on it, its left end at `at`: headings within a window.
    /// Returns where it ends.
    pub fn strip(&mut self, text: &str, at: V2, size: f32, color: Color) -> f32 {
        let style = stencil(size, lettering_on(color));
        let (w, h) = (self.width(text, style) + size * 1.1, size * 1.5);
        self.at(at, -0.01, V2::ONE, |pen| {
            let key = ("strip", w.round(), h, [color.r, color.g, color.b]);
            pen.cached(&key, V2::ZERO, |b| {
                let r = rect(0.0, -h / 2.0, w, h);
                scrap(b, shifted(r, v2(4.0, 5.0)), 2.5, 7, rgb(0x0b090b));
                scrap(b, r, 3.0, seed_of(r.size), color);
            });
            pen.text(text, v2(w / 2.0, 0.0), style);
        });
        at.x + w
    }

    /// A few words on a scrap in any colour, centred on `at`; `h` high.
    pub fn tag(&mut self, text: &str, at: V2, h: f32, color: Color) {
        let style = stencil(h * 0.68, lettering_on(color));
        let w = self.width(text, style) + h * 0.7;
        self.cached(&("tag", w.round(), h, [color.r, color.g, color.b]), at, |b| {
            let r = local(v2(w, h));
            scrap(b, r.grow(2.0), 1.5, 3, rgb(INK));
            scrap(b, r, 1.5, 4, color);
        });
        self.text(text, at, style);
    }

    /// A pictogram on a square cut out of coloured paper, `r` from the middle to its edge.
    pub fn stamp(&mut self, icon: &str, at: V2, r: f32, ink: Color, color: Color) {
        self.cached(&("stamp", r, [color.r, color.g, color.b]), at, |b| {
            let all = local(v2(r, r) * 2.0);
            let seed = (color.r * 70.0 + color.g * 30.0 + r) as u32;
            let depth = (r * 0.12).min(4.0);
            scrap(b, shifted(all, v2(0.09, 0.11) * r), depth, seed + 1, rgb(INK));
            scrap(b, all, depth, seed, color);
        });
        glyph(self, icon, at, r * 0.6, ink, color);
    }

    /// A box to tick with a marker; `r` from the middle to its edge.
    pub fn tick(&mut self, at: V2, r: f32, on: bool, off: bool) {
        self.cached(&("tick", r, on, off), at, |b| {
            let all = local(v2(r, r) * 2.0);
            scrap(b, all.grow(r * 0.16), 1.5, 5, rgb(INK));
            let paper = match (on, off) {
                (_, true) => rgb(0x9b9486),
                (true, _) => rgb(PAPER_WHITE),
                _ => rgb(0xcfc6b2),
            };
            scrap(b, all, 1.5, 6, paper);
            if on {
                // It does not stay within the lines.
                let p = |x: f32, y: f32| v2(x, y) * r;
                for (w, c) in [(0.62, PAPER_WHITE), (0.36, GO_DARK)] {
                    b.stroke(
                        &[p(-0.7, -0.05), p(-0.15, 0.6), p(1.05, -1.05)],
                        r * w,
                        rgb(c),
                        false,
                    );
                }
            }
        });
    }

    /// A place on paper where something could be stuck on: a dashed line.
    pub fn empty_slot(&mut self, r: Rect2, hot: bool) {
        self.cached(&("empty slot", r.size, hot), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size).grow(-2.0);
            if hot {
                scrap(b, r, 1.5, 2, rgb(YELLOW));
            }
            let ink = fade(rgb(INK), 0.45);
            let mut side = |from: V2, to: V2| {
                let n = (from.distance_to(to) / 12.0).round().max(1.0);
                for i in 0..n as u32 {
                    let at = |t: f32| from.lerp(to, (i as f32 + t) / n);
                    b.line(at(0.2), at(0.8), 2.5, ink);
                }
            };
            let [a, z, c, d] = corners(r);
            [(a, z), (z, c), (c, d), (d, a)].into_iter().for_each(|(p, q)| side(p, q));
        });
    }

    /// The name of a key or button, as a square of paper.
    pub fn cap(&mut self, r: Rect2, text: &str, size: f32) {
        self.cached(&("cap", r.size), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            b.poly(&corners(shifted(r.grow(2.0), v2(1.0, 2.0))), rgb(INK));
            b.poly(&corners(r), rgb(0xb9b09c));
            b.poly(&corners(rect(0.0, 0.0, r.size.x, r.size.y - 3.0)), rgb(PAPER_WHITE));
        });
        self.text(text, r.center() - v2(0.0, 1.5), stencil(size, rgb(INK)));
    }

    /// The frame of a picture that is stuck on something, drawn over its edges.
    pub fn photo(&mut self, r: Rect2, lit: bool, hot: bool) {
        self.cached(&("photo", r.size, lit, hot), r.position, |b| {
            let r = Rect2::new(V2::ZERO, r.size);
            let edge = |grow: f32, k: u32| gnawed(&corners(r.grow(grow)), 1.5, 40.0, k);
            b.stroke(&edge(3.5, 3), 7.0, rgb(INK), true);
            let (w, c) = match (lit, hot) {
                (true, _) => (5.0, YELLOW),
                (_, true) => (4.0, PAPER_WHITE),
                _ => (3.0, GREY),
            };
            b.stroke(&edge(1.0, 4), w, rgb(c), true);
        });
    }

    /// A place at a table: free, or taken by somebody or by a bot (`Some(true)`). On paper.
    pub fn head(&mut self, at: V2, r: f32, who: Option<bool>) {
        self.cached(&("head", r, who), at, |b| {
            let square = local(v2(r, r) * 2.0);
            match who {
                None => b.stroke(&corners(square.grow(-1.5)), 2.5, rgb(0x8d8475), true),
                Some(bot) => {
                    let (ink, eye) = if bot { (0x746d62, SLIP) } else { (INK, YELLOW) };
                    scrap(b, square, r * 0.16, 3, rgb(ink));
                    // Eyes, and what bots have on their heads.
                    for x in [-0.38, 0.38] {
                        let c = v2(x, -0.1) * r;
                        let e = v2(0.17, if bot { 0.17 } else { 0.32 }) * r;
                        b.poly(&corners(Rect2::new(c - e, e * 2.0)), rgb(eye));
                    }
                    if bot {
                        b.line(v2(0.0, -r), v2(0.0, -r * 1.5), 2.5, rgb(ink));
                    }
                }
            }
        });
    }

    /// Crossed out, with a marker: `r` is what is not wanted.
    pub fn crossed_out(&mut self, r: Rect2, width: f32, color: Color) {
        self.cached(&("crossed", r.size, width, [color.r, color.g, color.b]), r.position, |b| {
            let e = r.size;
            scrawl(b, v2(0.0, e.y), v2(e.x, 0.0), width, color, 3);
            scrawl(b, V2::ZERO, e, width, color, 8);
        });
    }

    /// A big rubber stamp across something: a word in a box, `turn`ed.
    pub fn stamped(&mut self, text: &str, at: V2, size: f32, color: Color, turn: f32) {
        let style = stencil(size, color);
        let (w, h) = (self.width(text, style) + size * 0.8, size * 1.45);
        self.at(at, turn, V2::ONE, |pen| {
            pen.cached(&("stamped", w.round(), h, [color.r, color.g, color.b]), V2::ZERO, |b| {
                let r = local(v2(w, h));
                b.stroke(&gnawed(&corners(r), 1.5, 30.0, 4), size * 0.11, color, true);
            });
            pen.text(text, V2::ZERO, style);
        });
    }

    /// A switch with hard edges, on or off by `shown` in 0..=1.
    pub fn switch(&mut self, r: Rect2, shown: f32, off: bool) {
        let half = r.size.x / 2.0;
        let on = shown > 0.5;
        self.fill(r.grow(3.0), rgb(if off { GREY } else { PAPER_EDGE }));
        self.fill(r, mix(rgb(NIGHT), rgb(if off { DIM } else { GO }), shown));
        let (label, x) = if on { ("ON", 0.5) } else { ("OFF", 1.5) };
        let at = r.position + v2(half * x, r.size.y / 2.0);
        self.text(label, at, stencil((r.size.y * 0.46).max(14.0), rgb(PAPER)));
        let knob = Rect2::new(r.position + v2(shown * half, 0.0), v2(half, r.size.y));
        self.fill(knob, rgb(INK));
        self.fill(knob.grow(-3.0), rgb(if off { QUIET } else { PAPER }));
        for dx in [-5.0, 0.0, 5.0] {
            let x = knob.center().x + dx;
            self.fill(
                rect(x - 1.0, r.position.y + r.size.y * 0.28, 2.0, r.size.y * 0.44),
                rgb(INK),
            );
        }
    }

    /// Words on ink with a stamp in front of them, `h` high and centred on `at`: what is going on.
    /// Returns how wide it is.
    pub fn plaque(&mut self, at: V2, h: f32, icon: &str, text: &str, color: Color) -> f32 {
        let style = stencil(h * 0.56, rgb(PAPER)).left();
        let w = self.width(text, style) + h * 1.5;
        let left = at.x - w / 2.0;
        self.glass(rect(left, at.y - h / 2.0, w, h), 0.0);
        self.stamp(icon, v2(left + h * 0.5, at.y), h * 0.42, rgb(INK), color);
        self.text(text, v2(left + h * 1.12, at.y), style);
        w
    }

    /// Won or still to be won: small squares, `n` of them, `step` apart, to the
    /// right of `at`.
    pub fn tally(&mut self, at: V2, step: f32, have: u8, n: u8, color: Color) {
        let r = (step * 0.36).min(7.0);
        for k in 0..n {
            let c = at + v2(step * (k as f32 + 0.5), 0.0);
            let square = |r: f32| Rect2::new(c - v2(r, r), v2(r, r) * 2.0);
            self.fill(square(r), if k < have { color } else { rgb(QUIET) });
            if k >= have {
                self.fill(square(r - 2.0), rgb(INK));
            }
        }
    }

    /// A bill that hangs a little crooked, `size` big and centred on `at`: a stamp, a headline and
    /// a few words. For places where there is nothing to see yet, and for bad news.
    pub fn notice(&mut self, at: V2, size: V2, icon: &str, title: &str, text: &str, color: Color) {
        self.at(at, -0.022, V2::ONE, |pen| {
            pen.poster(size, color);
            let top = -size.y / 2.0;
            let r = (size.y * 0.16).min(54.0);
            let c = v2(0.0, top + size.y * 0.09 + r);
            pen.stamp(icon, c, r, rgb(PAPER), color);
            let room = size.x - 70.0;
            let head = display((size.y * 0.17).clamp(44.0, 64.0), rgb(INK));
            let y = c.y + r + head.size * 0.78;
            pen.text_fit(&title.to_uppercase(), v2(0.0, y), room, head);
            let words = body(26.0, rgb(INK));
            pen.paragraph(
                text,
                v2(0.0, (y + head.size * 0.5 + size.y / 2.0 - size.y * 0.05) / 2.0),
                room,
                words,
            );
        });
    }

    /// Plain paper, taped to the wall, with a print in `color` along its foot.
    pub fn poster(&mut self, size: V2, color: Color) {
        self.cached(&("poster", size, [color.r, color.g, color.b]), V2::ZERO, |b| {
            let r = local(size);
            let seed = seed_of(size) + 21;
            shadow(b, r, 14.0, seed);
            scrap(b, r, 7.0, seed, rgb(PAPER));
            let foot =
                rect(r.position.x + 9.0, r.end().y - size.y * 0.42, size.x - 18.0, size.y * 0.4);
            dots(b, foot, 13.0, mix(rgb(PAPER), color, 0.42), |_, y| y * 0.85 - 0.3);
            taped_corners(b, r);
        });
    }

    /// The bad news of a page: a strip of red paper with a sign, its left end at `at`.
    pub fn complaint(&mut self, text: &str, at: V2, max: f32) {
        let style = body(24.0, rgb(PAPER_WHITE)).left();
        let w = self.width(text, style).min(max - 74.0) + 74.0;
        let r = rect(at.x, at.y - 27.0, w, 54.0);
        self.note(r, rgb(BAD_PAPER));
        self.text("!", at + v2(26.0, 0.0), stencil(36.0, rgb(YELLOW)));
        self.text_fit(text, at + v2(50.0, 0.0), max - 74.0, style);
    }
}
/// Paper that is not the first thing to look at.
const SLIP: u32 = 0xe0d6c1;
/// The marker that ticks boxes.
const GO_DARK: u32 = crate::style::colors::GOOD_ON_PAPER;
const BAD_PAPER: u32 = crate::style::colors::BAD_ON_PAPER;

fn burst_of(b: &mut Brush, r: f32) {
    burst(b, V2::ZERO, r, 12, 0.1, lighter(rgb(YELLOW), 0.12));
}
