//! What the interface shows differently when several people play on this machine: a status panel
//! for each of them, and choosing cards all at once.
//!
//! Colours are those of the blobs. The number of the seat (P1 to P4) goes with them everywhere.

use super::blob::{Pose, blob, player_color};
use super::icons::glyph;
use super::kit::*;
use super::state::{HudState, Local, Offer};
use super::{Shared, cards};
use crate::controls::{Deed, Kind};
use crate::couch::{Device, SEATS, Status};
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::cards::CardId;
use tumblefire_core::protocol::*;

/// Where somebody's status is: the first two on the left, the others on the right.
pub fn panel_rect(slot: usize) -> Rect2 {
    let x = [20.0, 330.0, W - 630.0, W - 320.0][slot.min(SEATS - 1)];
    rect(x, H - 88.0, 300.0, 68.0)
}
const CATCH_UP: V2 = v2(300.0, 246.0);

/// How visible something on top of the arena should be, given who is behind it.
fn see_through(hud: &HudState, r: Rect2) -> f32 {
    let alive = hud.states.values().filter(|p| p.alive());
    let gap = alive.map(|p| {
        // All maps are as wide as the screen.
        let at = p.pos.get();
        let at = v2(W / 2.0 + at.x * W / 32.0, H / 2.0 + at.y * W / 32.0);
        let near = v2(at.x.clamp(r.position.x, r.end().x), at.y.clamp(r.position.y, r.end().y));
        at.distance_to(near)
    });
    0.35 + 0.65 * smooth((gap.fold(f32::INFINITY, f32::min) - 30.0) / 50.0)
}

/// `P1`, on the player's colour.
pub fn badge(pen: &mut Pen, at: V2, slot: usize, color: Color, size: f32) {
    let r = Rect2::new(at - v2(size * 0.85, size * 0.6), v2(size * 1.7, size * 1.2));
    pen.round(r.grow(2.5), size * 0.45, rgb(INK));
    pen.round(r, size * 0.4, color);
    pen.text(&format!("P{}", slot + 1), at, display(size, rgb(INK)));
}

pub fn device_glyph(pen: &mut Pen, at: V2, size: f32, device: Device, color: Color) {
    match device {
        Device::Keyboard => {
            pen.round_line(
                rect(at.x - size * 1.3, at.y - size * 0.75, size * 2.6, size * 1.5),
                size * 0.3,
                (size * 0.18).max(2.0),
                color,
            );
            for (i, y) in [(0, -0.28), (1, -0.28), (2, -0.28), (3, -0.28)] {
                pen.circle(at + v2((i as f32 - 1.5) * 0.52, y) * size, size * 0.14, color);
            }
            pen.line(at + v2(-0.6, 0.3) * size, at + v2(0.6, 0.3) * size, size * 0.2, color);
        }
        Device::Pad(_) => {
            pen.round(
                rect(at.x - size * 1.25, at.y - size * 0.65, size * 2.5, size * 1.15),
                size * 0.55,
                color,
            );
            for s in [-1.0, 1.0] {
                pen.circle(at + v2(s * 0.85, 0.38) * size, size * 0.42, color);
            }
            let ink = rgb(INK);
            pen.line(at + v2(-0.9, -0.1) * size, at + v2(-0.4, -0.1) * size, size * 0.17, ink);
            pen.line(at + v2(-0.65, -0.35) * size, at + v2(-0.65, 0.15) * size, size * 0.17, ink);
            pen.circle(at + v2(0.5, 0.05) * size, size * 0.14, ink);
            pen.circle(at + v2(0.82, -0.22) * size, size * 0.14, ink);
        }
    }
}

/// What to press for something, small enough for a corner: a picture of the d-pad's directions,
/// or the name of the key.
pub fn key_cap(pen: &mut Pen, at: V2, s: &Shared, kind: Kind, deed: Deed, size: f32) {
    use crate::controls::{Source, pad};
    let source = s.settings.controls.sources(kind, deed).next();
    let turn = match source {
        Some(Source::Button(pad::UP)) => Some(0.0),
        Some(Source::Button(pad::RIGHT)) => Some(0.25),
        Some(Source::Button(pad::DOWN)) => Some(0.5),
        Some(Source::Button(pad::LEFT)) => Some(0.75),
        _ => None,
    };
    let text = source.map_or("?".into(), Source::label);
    let style = display(size * 1.2, rgb(INK));
    let w = if turn.is_some() { 0.0 } else { pen.width(&text, style) + size * 0.7 };
    let w = w.max(size * 2.0);
    let r = rect(at.x - w / 2.0, at.y - size, w, size * 2.0);
    pen.round(Rect2::new(r.position + v2(0.0, size * 0.22), r.size), size * 0.5, rgb(INK));
    pen.round(Rect2::new(r.position, r.size - v2(0.0, 2.0)), size * 0.5, rgb(CREAM));
    match turn {
        None => pen.text(&text, at - v2(0.0, 1.0), style),
        Some(turn) => pen.at(at - v2(0.0, 1.0), turn * TAU, V2::ONE, |pen| {
            let k = size * 0.6;
            pen.poly(&[v2(0.0, -k), v2(k, k * 0.7), v2(-k, k * 0.7)], rgb(INK));
        }),
    }
}

// ---------------------------------------------------------------- status

/// Along the bottom while the fight is on.
pub fn panels(pen: &mut Pen, s: &Shared, hud: &HudState) {
    for seat in &s.seats {
        let r = panel_rect(seat.slot);
        let local = hud.local(seat.slot);
        let entry = local.and_then(|l| hud.roster.get(&l.id));
        let look = entry.map_or(s.settings.profiles[seat.slot].look, |e| e.look);
        let state = local.and_then(|l| hud.states.get(&l.id)).filter(|p| p.alive());
        let trouble = trouble(seat);
        let alpha = if trouble.is_some() { 1.0 } else { see_through(hud, r) };
        pen.faded(alpha, |pen| {
            let color = player_color(look);
            pen.round(r, 20.0, rgb(INK).with_alpha(0.74));
            pen.round_line(r, 20.0, 3.0, color.with_alpha(0.9));
            let mid = r.center().y;
            let pose = Pose { dead: state.is_none(), ..Default::default() };
            let face = v2(r.position.x + 36.0, mid + 4.0);
            blob(pen, face, 21.0, PlayerLook { hat: 0, ..look }, pose);
            badge(pen, r.position + v2(20.0, 6.0), seat.slot, color, 17.0);
            let left = r.position.x + 70.0;
            let room = r.end().x - left - 14.0;
            let line = |pen: &mut Pen, top: &str, below: &str, color: u32| {
                let dy = if below.is_empty() { 0.0 } else { 12.0 };
                pen.text_fit(top, v2(left, mid - dy), room, display(21.0, rgb(color)).left());
                pen.text_fit(below, v2(left, mid + 14.0), room, body(16.0, rgb(LILAC)).left());
            };
            if let Some((top, below, color)) = &trouble {
                line(pen, top, below, *color);
            } else if entry.is_some_and(|e| e.spectator) {
                let jump = s.settings.controls.label(s.kind_of(seat.slot), Deed::Jump);
                let below = match local.and_then(|l| l.changing) {
                    Some(false) => "In next round".to_string(),
                    _ => format!("{jump}: join the game"),
                };
                line(pen, "Watching", &below, CREAM);
            } else if let Some(me) = state {
                vitals(pen, r, me);
            } else if let Some(l) = local {
                let name = entry.map_or("", |e| e.name.as_str());
                let below = l.respawning().map_or(String::new(), |s| format!("{s:.1} s"));
                line(pen, hud.sidelined(l).unwrap_or(name), &below, CREAM);
            }
            if let Some(team) = entry.and_then(|e| e.team) {
                super::teams::emblem(pen, r.position + v2(56.0, 56.0), 9.0, team);
            }
            if let Some(n) = local.and_then(|l| hud.lives(l.id)) {
                for i in 0..n.min(5) {
                    let at = v2(r.position.x + 80.0 + 22.0 * i as f32, r.position.y - 4.0);
                    glyph(pen, "heart", at, 9.5, rgb(0xff5a6e), rgb(INK));
                }
            }
            if seat.leaving > 0.0 {
                pen.round(r, 20.0, rgb(INK).with_alpha(0.85));
                let text = if seat.leaving < 1.0 { "Keep holding to drop out" } else { "Bye!" };
                pen.text(text, r.center() - v2(0.0, 10.0), display(20.0, rgb(CREAM)));
                let bar = rect(r.position.x + 24.0, mid + 12.0, 252.0, 10.0);
                pen.round(bar, 5.0, rgb(PANEL_HI));
                let w = (252.0 * seat.leaving as f32).max(10.0);
                pen.round(Rect2::new(bar.position, v2(w, 10.0)), 5.0, rgb(RED));
            }
        });
        if let Some(local) = local
            && let Some(offer) = local.offer.as_ref().filter(|_| trouble.is_none())
        {
            catch_up(pen, s, hud, local, offer, player_color(look));
        }
    }
}

/// Why somebody cannot play at the moment.
fn trouble(seat: &super::SeatView) -> Option<(String, String, u32)> {
    if let Some(left) = seat.lost {
        let below = format!("or press a button on another ({:.0} s)", left.max(0.0).ceil());
        return Some(("Reconnect controller".into(), below, YELLOW));
    }
    Some(match &seat.status {
        Status::In => return None,
        Status::Out | Status::Connecting => ("Joining...".into(), String::new(), CREAM),
        Status::Waiting(_) => ("Reconnecting...".into(), String::new(), YELLOW),
        Status::Refused(why) => {
            let hint = match seat.device {
                Device::Keyboard => "Enter: try again   Esc: menu",
                Device::Pad(_) => "A: try again   hold View: leave",
            };
            (why.clone(), hint.into(), 0xff8f8f)
        }
    })
}

/// Health, ammunition and pulse, right of the face.
fn vitals(pen: &mut Pen, r: Rect2, me: &PlayerState) {
    let (x, y, w) = (r.position.x + 70.0, r.position.y, 168.0);
    let share = clamp01(me.hp as f32 / me.max_hp.max(1) as f32);
    let color = if share > 0.55 {
        GREEN
    } else if share > 0.28 {
        YELLOW
    } else {
        RED
    };
    let bar = rect(x, y + 12.0, w, 22.0);
    pen.round(bar, 9.0, rgb(0x0d0918));
    if share > 0.0 {
        let fill = rect(x + 3.0, y + 15.0, ((w - 6.0) * share).max(11.0), 16.0);
        pen.round(fill, 6.0, rgb(color));
    }
    pen.text(&me.hp.to_string(), bar.center(), display(17.0, Color::WHITE).outline(3.0));
    if !me.reload.is_zero() || me.ammo == 0 {
        let bar = rect(x, y + 43.0, w, 11.0);
        pen.round(bar, 5.0, rgb(0x0d0918));
        let done = (w * (1.0 - me.reload.get())).max(11.0);
        pen.round(Rect2::new(bar.position, v2(done, 11.0)), 5.0, rgb(ORANGE));
    } else {
        let max = me.max_ammo.max(1);
        let step = (w / max as f32).min(20.0);
        for i in 0..max {
            let c = rgb(if i < me.ammo { 0xffe08a } else { 0x3c3358 });
            let shot = rect(x + i as f32 * step, y + 41.0, (step - 3.0).max(2.0), 15.0);
            pen.round(shot, 4.0, c);
        }
    }
    let c = v2(r.end().x - 32.0, r.center().y);
    pen.circle(c, 23.0, rgb(0x0d0918));
    if me.pulse_cooldown.is_zero() {
        pen.circle(c, 20.0 + (time() * 4.0).sin(), rgb(BLUE));
        glyph(pen, "pulse", c, 13.0, Color::WHITE, rgb(BLUE));
    } else {
        glyph(pen, "pulse", c, 11.0, rgb(0x5a4f80), rgb(INK));
        let done = TAU * (1.0 - me.pulse_cooldown.get());
        pen.arc(c, 20.0, -PI / 2.0, -PI / 2.0 + done, 5.0, rgb(BLUE));
    }
}

/// Cards to take without stopping to fight, on top of the player's panel.
fn catch_up(pen: &mut Pen, s: &Shared, hud: &HudState, l: &Local, o: &Offer, color: Color) {
    let below = panel_rect(l.slot);
    let r = Rect2::new(below.position - v2(0.0, CATCH_UP.y + 10.0), CATCH_UP);
    let arrive = back_out(o.age as f32 / 0.35);
    let kind = s.kind_of(l.slot);
    pen.faded(see_through(hud, r) * clamp01(arrive), |pen| {
        pen.at(v2(0.0, (1.0 - arrive) * 80.0), 0.0, V2::ONE, |pen| {
            pen.boxed(r, 20.0, Some(rgb(INK).with_alpha(0.84)), Some((3.0, color)), None);
            let (x, y) = (r.position.x, r.position.y);
            pen.text("CATCH-UP PICK", v2(x + 16.0, y + 20.0), display(18.0, rgb(CREAM)).left());
            if o.offer.more > 0 {
                let more = format!("{} more", o.offer.more);
                let at = v2(r.end().x - 14.0, y + 20.0);
                pen.text(&more, at, body(16.0, rgb(YELLOW)).right());
            }
            let n = o.offer.cards.len().max(1) as f32;
            let h = (r.size.y - 52.0) / n;
            for (i, &card) in o.offer.cards.iter().enumerate() {
                let row = rect(x + 12.0, y + 36.0 + i as f32 * h, r.size.x - 24.0, h - 6.0);
                let mine = o.chosen.map(|c| c.0 as usize);
                pen.faded(if mine.is_none_or(|c| c == i) { 1.0 } else { 0.3 }, |pen| {
                    cards::line(pen, card, row, mine == Some(i));
                    if mine.is_none()
                        && let Some(&deed) = Deed::PICKS.get(i)
                    {
                        key_cap(pen, row.position + v2(6.0, 8.0), s, kind, deed, 12.0);
                    }
                });
            }
            let share = clamp01((o.left / o.total.max(0.1)) as f32);
            let bar = rect(x + 14.0, r.end().y - 13.0, (r.size.x - 28.0) * share, 5.0);
            pen.round(bar, 2.0, rgb(if o.left < 4.0 { RED } else { ORANGE }));
        });
    });
}

// ---------------------------------------------------------------- choosing cards

/// How the screen is divided among those who choose: with up to two, they get proper cards; with
/// more, wide tiles below each other, which can be read from a couch.
pub struct Layout {
    pub columns: Vec<Rect2>,
    tiles: bool,
}

impl Layout {
    pub fn new(n: usize) -> Self {
        let (w, gap) = match n {
            0 | 1 => (1240.0, 0.0),
            2 => (916.0, 28.0),
            3 => (610.0, 22.0),
            _ => (458.0, 16.0),
        };
        let left = (W - n as f32 * (w + gap) + gap) / 2.0;
        // Two times three cards are not that high.
        let (y, h) = if n == 2 { (258.0, 570.0) } else { (226.0, 726.0) };
        let column = |i: usize| rect(left + i as f32 * (w + gap), y, w, h);
        Self { columns: (0..n).map(column).collect(), tiles: n > 2 }
    }

    /// Of a card (which is drawn around the centre), or a tile.
    fn card(&self, column: usize, i: usize, n: usize) -> Rect2 {
        let c = self.columns[column];
        let (i, n) = (i as f32, n.max(1) as f32);
        if self.tiles {
            let h = (c.size.y - 96.0) / n;
            return rect(
                c.position.x + 16.0,
                c.position.y + 80.0 + i * h,
                c.size.x - 32.0,
                h - 12.0,
            );
        }
        let step = (c.size.x - 24.0) / n;
        let k = ((step - 14.0) / cards::CARD.x).min(1.08);
        let mid = c.position + v2(12.0 + step * (i + 0.5), 80.0 + (c.size.y - 96.0) / 2.0);
        Rect2::new(mid - cards::CARD * k / 2.0, cards::CARD * k)
    }
}

/// Where on the screen the menu of one player goes, which is as wide as a panel: above their
/// panel, but not in front of cards that others choose from.
pub fn menu_x(hud: Option<&HudState>, slot: usize) -> f32 {
    let usual = panel_rect(slot).position.x;
    let Some(hud) = hud.filter(|h| h.picking_fullscreen()) else { return usual };
    let pickers = hud.local_pickers();
    let columns = Layout::new(pickers.len()).columns;
    match pickers.iter().position(|l| l.slot == slot) {
        Some(own) => columns[own].center().x - panel_rect(slot).size.x / 2.0,
        // Next to a single column there is room.
        None if columns.len() == 1 && slot * 2 < SEATS => panel_rect(0).position.x,
        None if columns.len() == 1 => panel_rect(SEATS - 1).position.x,
        None => usual,
    }
}

/// The card under the mouse.
pub fn card_at(hud: &HudState, slot: usize, at: V2) -> Option<usize> {
    let pickers = hud.local_pickers();
    let column = pickers.iter().position(|l| l.slot == slot)?;
    let n = pickers[column].offer.as_ref()?.offer.cards.len();
    let layout = Layout::new(pickers.len());
    (0..n).find(|&i| layout.card(column, i, n).contains_point(at))
}

/// Everybody here who gets a card, side by side.
pub fn picks(pen: &mut Pen, s: &Shared, hud: &HudState) {
    let pickers = hud.local_pickers();
    let offers = || pickers.iter().filter_map(|l| l.offer.as_ref());
    let age = offers().map(|o| o.age).fold(0.0, f64::max) as f32;
    let pop = back_out(age / 0.4);
    pen.at(v2(W / 2.0, 158.0), -0.01, v2(pop, pop), |pen| {
        let title = if pickers.len() > 1 { "PICK YOUR CARDS" } else { "PICK A CARD" };
        pen.text(title, V2::ZERO, display(52.0, rgb(CREAM)).outline(6.0));
    });
    if let Some(o) =
        offers().filter(|o| o.chosen.is_none()).min_by(|a, b| a.left.total_cmp(&b.left))
    {
        timer(pen, o, rect(W / 2.0 - 300.0, 192.0, 600.0, 18.0));
    }
    let layout = Layout::new(pickers.len());
    for (i, l) in pickers.iter().enumerate() {
        let arrive = back_out((age - 0.08 * i as f32) / 0.4);
        pen.at(v2(0.0, (1.0 - arrive) * 900.0), 0.0, V2::ONE, |pen| {
            column(pen, s, hud, l, &layout, i);
        });
    }
}

pub fn timer(pen: &mut Pen, o: &Offer, r: Rect2) {
    let share = clamp01((o.left / o.total.max(0.1)) as f32);
    let hurry = o.left < 4.0;
    let color = if hurry { rgb(RED) } else { rgb(ORANGE) };
    let r = if hurry { r.grow((time() * 14.0).sin() + 1.0) } else { r };
    pen.boxed(r, 20.0, Some(rgb(0x2b2440)), Some((3.0, rgb(PANEL_HI))), None);
    let inner = r.grow(-4.0);
    let w = (inner.size.x * share).max(inner.size.y);
    pen.round(Rect2::new(inner.position, v2(w, inner.size.y)), 20.0, color);
}

fn column(pen: &mut Pen, s: &Shared, hud: &HudState, l: &Local, layout: &Layout, index: usize) {
    let area = layout.columns[index];
    let Some(entry) = hud.roster.get(&l.id) else { return };
    let color = player_color(entry.look);
    let picked = hud.pickers.iter().find(|p| p.id == l.id).and_then(|p| p.picked);
    let chosen = l.offer.as_ref().and_then(|o| o.chosen).map(|c| c.0 as usize);
    let done = l.offer.is_none() && picked.is_some();
    let seat = s.seats.iter().find(|x| x.slot == l.slot);

    let shade = mix(rgb(0x1c1530), color, if done { 0.18 } else { 0.1 });
    pen.boxed(area, 30.0, Some(shade.with_alpha(0.94)), Some((4.0, color)), None);
    let (x, y) = (area.position.x, area.position.y + 42.0);
    blob(pen, v2(x + 46.0, y + 4.0), 25.0, entry.look, Pose::default());
    badge(pen, v2(x + 104.0, y), l.slot, color, 24.0);
    let hint = if seat.is_some_and(|v| v.lost.is_some()) {
        "Reconnect controller!".to_string()
    } else if done || chosen.is_some() {
        String::new()
    } else if s.kind_of(l.slot) == Kind::Keyboard {
        // As they are bound.
        let key = |d| s.settings.controls.label(Kind::Keyboard, d);
        let keys: Vec<_> = Deed::PICKS.into_iter().map(key).collect();
        format!("{} or click", keys.join(" "))
    } else {
        "D-pad and A".into()
    };
    let style = body(20.0, rgb(LILAC)).right();
    let hint_w = pen.width(&hint, style);
    let room = area.size.x - 150.0 - hint_w - 34.0;
    pen.text_fit(&entry.name, v2(x + 138.0, y), room, display(29.0, rgb(CREAM)).left());
    pen.text(&hint, v2(area.end().x - 20.0, y), style);

    let owned = |id: CardId| entry.cards.iter().filter(|&&c| c == id).count();
    if let Some(offer) = &l.offer {
        let n = offer.offer.cards.len();
        for (i, &id) in offer.offer.cards.iter().enumerate() {
            let hot = l.cursor == Some(i) && chosen.is_none() || chosen == Some(i);
            let r = layout.card(index, i, n);
            let fade = if chosen.is_none_or(|c| c == i) { 1.0 } else { 0.25 };
            let since = offer.age as f32 - 0.25 - 0.1 * i as f32;
            pen.faded(fade * smooth(since / 0.15), |pen| {
                let grow = if hot { 1.03 + 0.008 * (time() * 6.0).sin() } else { 1.0 };
                let grow = v2(grow, grow);
                if layout.tiles {
                    pen.at(r.center(), 0.0, grow, |pen| {
                        let r = Rect2::new(r.size / -2.0, r.size);
                        if hot {
                            pen.round(r.grow(7.0), 29.0, rgb(CREAM));
                        }
                        cards::tile(pen, id, r, owned(id), hot);
                    });
                } else {
                    let k = r.size.x / cards::CARD.x;
                    let fan = (i as f32 - (n - 1) as f32 / 2.0) * 0.02;
                    let turn = if hot { 0.0 } else { fan };
                    pen.at(r.center(), turn, grow * k, |pen| {
                        if hot {
                            let ring = Rect2::new(cards::CARD / -2.0, cards::CARD).grow(12.0);
                            pen.round(ring, 46.0, rgb(CREAM));
                        }
                        cards::flipping(pen, id, since / 0.4, hot as u8 as f32, owned(id));
                    });
                }
                if chosen.is_none()
                    && s.kind_of(l.slot) == Kind::Keyboard
                    && let Some(&deed) = Deed::PICKS.get(i)
                {
                    key_cap(pen, r.position + v2(10.0, 10.0), s, Kind::Keyboard, deed, 17.0);
                }
            });
        }
        if offer.offer.more > 0 {
            let more = format!("{} more after this", offer.offer.more);
            let style = display(20.0, rgb(INK));
            let size = v2(pen.width(&more, style) + 32.0, 34.0);
            let at = v2(area.center().x, area.end().y);
            pen.round(Rect2::new(at - size / 2.0, size), 17.0, color);
            pen.text(&more, at, style);
        }
        return;
    }
    let Some((card, auto, age)) = picked else { return };
    // Between the name and the badge.
    let (top, bottom) = (area.position.y + 80.0, area.end().y - 84.0);
    let mid = v2(area.center().x, (top + bottom) / 2.0);
    let size = v2(area.size.x - 60.0, bottom - top) / cards::CARD;
    let k = size.x.min(size.y).min(1.0);
    pen.at(mid, 0.0, v2(k, k), |pen| {
        cards::flipping(pen, card, 1.0, 0.0, owned(card).saturating_sub(1));
    });
    let k = back_out(age as f32 / 0.3).max(0.0);
    let at = v2(mid.x, area.end().y - 44.0);
    pen.at(at, -0.05, v2(k, k), |pen| {
        let text = if auto { "OUT OF TIME" } else { "READY!" };
        let style = display(40.0, rgb(INK));
        let w = pen.width(text, style) + 50.0;
        pen.round(rect(-w / 2.0 - 4.0, -33.0, w + 8.0, 66.0), 26.0, rgb(INK));
        pen.round(rect(-w / 2.0, -29.0, w, 58.0), 24.0, if auto { rgb(GREY) } else { rgb(GREEN) });
        pen.text(text, V2::ZERO, style);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_on_the_screen() {
        for n in 1..=SEATS {
            let layout = Layout::new(n);
            for (c, column) in layout.columns.iter().enumerate() {
                assert!(column.position.x >= 8.0 && column.end().x <= W - 8.0, "{n} {column:?}");
                assert!(c == 0 || layout.columns[c - 1].end().x < column.position.x);
                for i in 0..3 {
                    let card = layout.card(c, i, 3);
                    assert!(column.encloses(card), "{n}: {card:?} in {column:?}");
                }
            }
        }
        assert!(panel_rect(1).end().x < W / 2.0 - 300.0);
        assert!(panel_rect(2).position.x > W / 2.0 + 300.0);
    }
}
