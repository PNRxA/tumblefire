//! Labels in the world: names, health, ammo, cooldowns, damage numbers and emotes.

use super::blob::Blob;
use super::brush::*;
use super::layers::Text;
use super::theme::*;
use crate::style::colors;
use crate::style::ink::{gnawed, mark};
use godot::builtin::{Color, Vector2};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tumblefire_core::protocol::*;

/// The interface shows the players along the top of the screen; keep labels out from under it.
const HUD_HEIGHT: f32 = 82.0;

struct Number {
    pos: Vector2,
    vel: Vector2,
    age: f32,
    amount: u32,
    /// Hits on the same victim in quick succession add up.
    of: PlayerId,
    heal: bool,
}

struct Bubble {
    emote: u8,
    age: f32,
}

#[derive(Default)]
pub struct Tags {
    numbers: Vec<Number>,
    emotes: BTreeMap<PlayerId, Bubble>,
}

/// Emote numbers wrap at this. In order: laugh, heart, angry, wow, cry, question, star, skull.
pub const EMOTES: u8 = 8;

impl Tags {
    pub fn clear(&mut self) {
        self.numbers.clear();
    }

    pub fn amount(&mut self, of: PlayerId, pos: Vector2, amount: u32, heal: bool) {
        let recent = |n: &&mut Number| n.of == of && n.heal == heal && n.age < 0.25;
        if let Some(n) = self.numbers.iter_mut().find(recent) {
            n.amount += amount;
            n.age = n.age.min(0.05);
            return;
        }
        let side = if self.numbers.len().is_multiple_of(2) { 1.0 } else { -1.0 };
        self.numbers.push(Number { pos, vel: v2(side * 45.0, -190.0), age: 0.0, amount, of, heal });
    }
    pub fn emote(&mut self, id: PlayerId, emote: u8) {
        self.emotes.insert(id, Bubble { emote: emote % EMOTES, age: 0.0 });
    }

    pub fn update(&mut self, dt: f32) {
        self.numbers.retain_mut(|n| {
            n.age += dt;
            n.vel *= 1.0 - (dt * 3.0).min(1.0);
            n.pos += n.vel * dt;
            n.age < 0.95
        });
        self.emotes.retain(|_, e| {
            e.age += dt;
            e.age < 2.2
        });
    }

    pub fn paint_numbers(&self, text: &mut Text) {
        for n in &self.numbers {
            let pop = 1.0 + 0.7 * (1.0 - n.age / 0.12).max(0.0);
            let size = (0.75 + n.amount as f32 / 110.0).min(1.5) * pop;
            let alpha = ((0.95 - n.age) * 4.0).min(1.0);
            let (label, color) = if n.heal {
                (format!("+{}", n.amount), rgb(HEAL))
            } else {
                let heat = (n.amount as f32 / 60.0).min(1.0);
                (n.amount.to_string(), mix(rgb(0xfff4d6), rgb(0xff6a3a), heat))
            };
            text.label(&label, n.pos, size, fade(color, alpha));
        }
    }

    pub fn paint_emotes(&self, blobs: &BTreeMap<PlayerId, Blob>, b: &mut Brush) {
        for (id, e) in &self.emotes {
            let Some(blob) = blobs.get(id).filter(|b| b.alive) else { continue };
            // Overshoots a little when popping up.
            let k = (e.age / 0.22).min(1.0);
            let grow = 1.0 + 2.7 * (k - 1.0).powi(3) + 1.7 * (k - 1.0).powi(2);
            let grow = grow * ((2.2 - e.age) * 8.0).min(1.0);
            let at = blob.pos + v2(blob.radius + 52.0, -blob.radius - 50.0);
            let xf = Xf::at(at).scale(grow, grow).rotate((e.age * 5.0).sin() * 0.05);
            let tail = [v2(-24.0, 12.0), v2(-46.0, 40.0), v2(-6.0, 24.0)];
            b.poly(&xf.all(&inset(&tail, -4.0)), rgb(INK));
            b.oval(&xf, v2(0.0, 0.0), v2(34.0, 30.0), rgb(INK));
            b.oval(&xf, v2(0.0, 0.0), v2(30.0, 26.0), Color::WHITE);
            b.poly(&xf.all(&tail), Color::WHITE);
            icon(b, &xf, e.emote);
        }
    }
}

/// A small face or symbol, about 40 px wide around the origin of `xf`.
pub fn icon(b: &mut Brush, xf: &Xf, emote: u8) {
    let ink = rgb(INK);
    let curve = |c: Vector2, r: Vector2, from: f32, to: f32| -> Vec<Vector2> {
        (0..=8)
            .map(|k| {
                let d = dir(from + (to - from) * k as f32 / 8.0);
                xf.p(c + v2(d.x * r.x, d.y * r.y))
            })
            .collect()
    };
    let face = |b: &mut Brush, c: u32| {
        b.oval(xf, v2(0.0, 0.0), v2(20.0, 20.0), ink);
        b.oval(xf, v2(0.0, 0.0), v2(17.0, 17.0), rgb(c));
    };
    let eyes = |b: &mut Brush, h: f32| {
        for x in [-6.5, 6.5] {
            b.oval(xf, v2(x, -4.0), v2(2.6, h), ink);
        }
    };
    match emote {
        0 => {
            face(b, 0xffd23f);
            for x in [-7.0, 7.0] {
                b.polyline(&curve(v2(x, -2.0), v2(4.0, 5.0), PI, TAU), 3.0, ink);
            }
            b.poly(&curve(v2(0.0, 3.0), v2(10.0, 10.0), 0.0, PI), ink);
            b.poly(&curve(v2(0.0, 8.5), v2(5.5, 3.5), 0.0, PI), rgb(0xff5a6e));
        }
        1 => {
            for (grow, c) in [(4.0, ink), (0.0, rgb(0xff4f6e))] {
                for x in [-7.5, 7.5] {
                    b.oval(xf, v2(x, -5.0), v2(9.0 + grow, 9.0 + grow), c);
                }
                let tip = [
                    v2(-15.5 - grow, -1.0),
                    v2(0.0, -8.0 - grow),
                    v2(15.5 + grow, -1.0),
                    v2(0.0, 17.0 + grow * 1.4),
                ];
                b.poly(&xf.all(&tip), c);
            }
            b.oval(xf, v2(-8.0, -8.0), v2(3.0, 2.4), fade(Color::WHITE, 0.9));
        }
        2 => {
            face(b, 0xff6b4a);
            eyes(b, 3.0);
            for s in [-1.0, 1.0] {
                b.line(xf.p(v2(s * 11.0, -11.0)), xf.p(v2(s * 3.0, -7.0)), 3.5, ink);
            }
            b.polyline(&curve(v2(0.0, 11.0), v2(7.0, 5.0), PI, TAU), 3.0, ink);
        }
        3 => {
            face(b, 0xffd23f);
            eyes(b, 4.0);
            b.oval(xf, v2(0.0, 8.0), v2(4.5, 6.0), ink);
        }
        4 => {
            face(b, 0x7fc4ff);
            eyes(b, 3.0);
            b.polyline(&curve(v2(0.0, 11.0), v2(6.0, 4.0), PI, TAU), 3.0, ink);
            for x in [-9.0, 9.0] {
                b.oval(xf, v2(x, 5.0), v2(3.0, 5.0), Color::WHITE);
            }
        }
        5 => {
            let hook = curve(v2(0.0, -7.0), v2(8.0, 8.0), -PI, FRAC_PI_2);
            b.polyline(&hook, 6.0, ink);
            b.line(xf.p(v2(0.0, 1.0)), xf.p(v2(0.0, 5.0)), 6.0, ink);
            b.oval(xf, v2(0.0, 14.0), v2(3.8, 3.8), ink);
        }
        6 => {
            let star = |r: f32| xf.all(&star_points(v2(0.0, 1.0), r, r * 0.5, 5, 0.0));
            b.poly(&star(24.0), ink);
            b.star(xf.p(v2(0.0, 1.0)), &star(17.5), rgb(0xffe25e), rgb(0xffc02e));
        }
        _ => {
            b.oval(xf, v2(0.0, -3.0), v2(18.0, 16.0), ink);
            b.poly(&xf.all(&rect_points(v2(0.0, 12.0), v2(10.0, 8.0))), ink);
            b.oval(xf, v2(0.0, -3.0), v2(15.0, 13.0), rgb(0xf2f0e6));
            b.poly(&xf.all(&rect_points(v2(0.0, 11.0), v2(7.0, 6.0))), rgb(0xf2f0e6));
            for x in [-6.0, 6.0] {
                b.oval(xf, v2(x, -2.0), v2(4.2, 4.8), ink);
                b.line(xf.p(v2(x * 0.4, 12.0)), xf.p(v2(x * 0.4, 17.0)), 2.0, ink);
            }
        }
    }
}

/// Tells the players on this machine which blob is theirs.
pub struct Marker {
    /// With several of them, whose it is.
    pub seat: Option<usize>,
    pub color: Color,
}

/// What else to tell about somebody.
#[derive(Clone, Copy, Default)]
pub struct Extra {
    pub team: Option<u8>,
    /// Of a bot.
    pub level: Option<BotLevel>,
    /// Left, and at the start.
    pub lives: Option<(u8, u8)>,
    /// Has the hill.
    pub king: bool,
}

/// Name, health and, for local players, ammunition, reload and pulse. `half` is half the size
/// of the arena.
#[allow(clippy::too_many_arguments)]
pub fn paint_status(
    blob: &Blob,
    s: &PlayerState,
    name: &str,
    marker: Option<Marker>,
    extra: Extra,
    half: Vector2,
    time: f32,
    b: &mut Brush,
    text: &mut Text,
) {
    let (r, pos, top) = (blob.radius, blob.pos, -half.y);
    let you = marker.is_some();
    let headroom = if blob.look.hat == 0 { 0.0 } else { 16.0 };
    let mut bar = pos - v2(0.0, r + 24.0 + headroom);
    // Below the blob when there is no room above, but not for one that is out of sight anyway.
    if bar.y < top + HUD_HEIGHT + 22.0 && pos.y > top {
        bar.y = pos.y + r + if you { 62.0 } else { 38.0 };
    }
    let w: f32 = if you { 40.0 } else { 33.0 };
    // Stay readable at the edge of the screen. For those beyond it there is an arrow instead.
    if pos.x.abs() < half.x + r {
        let room = half.x - 12.0 - w.max(text.width(name, if you { 0.5 } else { 0.44 }) * 0.5);
        bar.x = bar.x.clamp(-room, room);
    }
    let h = if you { 5.5 } else { 4.5 };
    let block = |b: &mut Brush, from: f32, to: f32, c: Color, grow: f32| {
        let (x0, x1) = (-w + 2.0 * w * from, -w + 2.0 * w * to);
        if x1 - x0 > 0.5 {
            let half = v2((x1 - x0) * 0.5 + grow, h + grow);
            b.poly(&rect_points(bar + v2((x0 + x1) * 0.5, 0.0), half), c);
        }
    };
    block(b, 0.0, 1.0, fade(rgb(INK), 0.9), 3.0);
    block(b, 0.0, 1.0, rgb(colors::NIGHT), 0.0);
    block(b, 0.0, blob.hp_trail, Color::WHITE, 0.0);
    let good = mix(rgb(0xff4b3e), rgb(0xffc93c), blob.hp * 2.0);
    let color = mix(good, rgb(0x74e35c), blob.hp * 2.0 - 1.0);
    let color = if blob.hp < 0.3 { lighter(color, 0.3 + 0.3 * (time * 9.0).sin()) } else { color };
    block(b, 0.0, blob.hp, color, 0.0);
    // Quarters, to read it at a glance.
    for k in 1..4 {
        let x = -w + 2.0 * w * k as f32 / 4.0;
        b.poly(&rect_points(bar + v2(x, 0.0), v2(1.1, h)), rgb(INK));
    }

    let name_at = bar - v2(0.0, 13.0);
    let edge = name_tag(b, text, name, name_at, if you { 0.5 } else { 0.44 }, blob.look, you);
    if let Some(team) = extra.team {
        super::hill::paint_badge(b, name_at - v2(edge + 15.0, 7.0), 8.0, team);
    }
    if let Some(level) = extra.level {
        // Dots, one more for each step up.
        let n = level as i32 + 1;
        for i in 0..n {
            let at = name_at + v2(edge + 11.0 + i as f32 * 6.5, -7.0);
            b.circle(at, 4.2, fade(rgb(INK), 0.8));
            b.circle(at, 2.5, rgb(crate::ui::rules::level_color(level)));
        }
    }
    let mut name_at = name_at;
    if let Some((left, of)) = extra.lives {
        name_at.y -= 27.0;
        super::hill::paint_lives(b, name_at, left, of);
        name_at.y += 6.0;
    }
    if extra.king {
        name_at.y -= 30.0;
        super::hill::paint_crown(b, name_at, 15.0, rgb(0xffd23f), rgb(INK));
        name_at.y += 6.0;
    }

    let reloading = !s.reload.is_zero();
    if let Some(Marker { seat, color }) = marker {
        // bouncing marker, insistent right after spawning
        let fresh = (1.0 - (blob.since_spawn - 1.6).max(0.0)).clamp(0.0, 1.0);
        let y = name_at.y - 24.0 - (time * 5.0).sin().abs() * (4.0 + 10.0 * fresh);
        let k = 1.0 + 0.9 * fresh;
        let y = y.max(top + HUD_HEIGHT + 14.0);
        let arrow = |grow: f32| {
            [v2(-10.0 - grow, -9.0 - grow), v2(10.0 + grow, -9.0 - grow), v2(0.0, 6.0 + grow * 1.5)]
                .map(|p| v2(pos.x, y - 8.0 * fresh) + p * k)
        };
        b.poly(&arrow(3.5), rgb(INK));
        b.poly(&arrow(0.0), color);
        if let Some(seat) = seat {
            let at = v2(pos.x, y - 8.0 * fresh - 22.0 * k);
            text.label(&format!("P{}", seat + 1), at, 0.55 * k, lighter(color, 0.25));
        }
        if fresh > 0.0 {
            let pulse = (time * 1.6).fract();
            b.ring(
                pos,
                r + 14.0 + pulse * 46.0,
                5.0 * (1.0 - pulse),
                fade(color, fresh * (1.0 - pulse)),
            );
        }

        // ammunition or reload, below the blob
        let foot = pos + v2(0.0, r + 18.0);
        if reloading {
            let done = 1.0 - s.reload.get();
            let half = 30.0;
            b.line(foot - v2(half, 0.0), foot + v2(half, 0.0), 12.0, fade(rgb(INK), 0.9));
            b.line(foot - v2(half, 0.0), foot + v2(half, 0.0), 6.0, rgb(colors::NIGHT));
            b.line(
                foot - v2(half, 0.0),
                foot + v2(half * (done * 2.0 - 1.0), 0.0),
                6.0,
                rgb(colors::YELLOW),
            );
        } else {
            let n = s.max_ammo.clamp(1, 30) as i32;
            let per_row = 12;
            for i in 0..n {
                let (row, col) = (i / per_row, i % per_row);
                let in_row = (n - row * per_row).min(per_row);
                let x = (col as f32 - (in_row - 1) as f32 * 0.5) * 9.5;
                let at = foot + v2(x, row as f32 * 14.0);
                let full = i < s.ammo as i32;
                b.line(at - v2(0.0, 2.5), at + v2(0.0, 2.5), 8.5, fade(rgb(INK), 0.85));
                if full {
                    b.line(at - v2(0.0, 2.5), at + v2(0.0, 2.5), 4.6, rgb(colors::PAPER));
                }
            }
        }
        // pulse cooldown around the blob
        if !s.pulse_cooldown.is_zero() {
            let done = 1.0 - s.pulse_cooldown.get();
            let ring = r + 9.0;
            b.ring(pos, ring, 5.0, fade(rgb(INK), 0.35));
            b.arc(pos, ring, 3.4, -FRAC_PI_2, -FRAC_PI_2 + TAU * done, fade(rgb(SHIELD), 0.9));
        }
    } else if reloading {
        let done = 1.0 - s.reload.get();
        let at = bar + v2(w + 15.0, 0.0);
        b.ring(at, 6.0, 7.0, fade(rgb(INK), 0.8));
        b.arc(at, 6.0, 3.4, -FRAC_PI_2, -FRAC_PI_2 + TAU * done, rgb(colors::YELLOW));
    }
}

/// A strip of paper in the colour of the player, with their mark and name in ink. `at` is on the
/// baseline. Returns half of its width.
fn name_tag(
    b: &mut Brush,
    text: &mut Text,
    name: &str,
    at: Vector2,
    size: f32,
    look: super::blob::Look,
    you: bool,
) -> f32 {
    let seed = name.bytes().fold(7u32, |a, c| a.wrapping_mul(31).wrapping_add(c as u32));
    let tall = size * 19.0;
    let sign = tall * 0.62;
    let half = v2(text.width(name, size) * 0.5 + 8.0 + sign * 1.3, tall);
    let mid = at - v2(0.0, tall * 0.62);
    let xf = Xf::new(mid, (hash(seed) - 0.5) * 0.09);
    let strip = xf.all(&rect_points(v2(0.0, 0.0), half));
    let fill = lighter(look.color, 0.12);
    let ink = colors::lettering_on(fill);
    if you {
        b.poly(&inset(&strip, -6.5), rgb(INK));
        b.poly(&inset(&strip, -4.2), rgb(colors::YELLOW));
    }
    b.poly(&inset(&strip, -2.2), rgb(INK));
    b.star(mid, &gnawed(&strip, 1.6, 9.0, seed), fill, fill);
    mark(b, xf.p(v2(4.0 + sign - half.x, 0.0)), sign, look.mark, ink);
    text.plain(name, at + v2(sign * 1.3, 0.0), size, ink);
    half.x
}

/// Points at blobs that are outside the visible area.
pub fn paint_offscreen(blob: &Blob, half: Vector2, b: &mut Brush) {
    let (p, r) = (blob.pos, blob.radius);
    let edge = v2(
        p.x.clamp(-half.x + 46.0, half.x - 46.0),
        p.y.clamp(-half.y + HUD_HEIGHT + 46.0, half.y - 46.0),
    );
    let away = v2((p.x.abs() - half.x - r * 0.3).max(0.0), (p.y.abs() - half.y - r * 0.3).max(0.0));
    if away.length() < 1.0 {
        return;
    }
    let out = (p - edge).try_normalized().unwrap_or(v2(0.0, -1.0));
    let k = (1.0 - away.length() / 1400.0).clamp(0.45, 1.0);
    let side = v2(-out.y, out.x);
    let tip = edge + out * 40.0 * k;
    let arrow = [tip, edge + out * 8.0 + side * 24.0 * k, edge + out * 8.0 - side * 24.0 * k];
    b.poly(&inset(&arrow, -4.0), rgb(INK));
    b.circle(edge, 27.0 * k + 4.0, rgb(INK));
    b.poly(&arrow, rgb(colors::PAPER_WHITE));
    b.circle(edge, 27.0 * k, rgb(colors::PAPER_WHITE));
    b.circle(edge, 21.0 * k, blob.look.color);
    let ink = colors::lettering_on(blob.look.color);
    mark(b, edge, 12.0 * k, blob.look.mark, ink);
}
