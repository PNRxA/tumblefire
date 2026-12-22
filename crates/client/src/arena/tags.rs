//! Labels in the world: names, health, ammo, cooldowns, damage numbers and emotes.

use super::blob::Blob;
use super::brush::*;
use super::layers::Text;
use super::stencil::Stencil;
use super::theme::*;
use crate::style::colors;
use crate::style::ink::{gnawed, mark};
use godot::builtin::{Color, Rect2, Vector2};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, TAU};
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
    /// How far names are moved up, to clear those of others.
    lifts: BTreeMap<PlayerId, f32>,
    /// How much of the way there they get in the current frame, 0..=1.
    follow: f32,
    /// Where names are in the current frame.
    taken: Vec<Rect2>,
}

/// Emote numbers wrap at this. In order: laugh, heart, angry, wow, cry, question, star, skull.
pub const EMOTES: u8 = 8;

impl Tags {
    pub fn clear(&mut self) {
        self.numbers.clear();
        self.lifts.clear();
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

    /// Finds a place for a name that wants to be at `r` and must stay below `top`. Returns how far
    /// up that is; gets there within a few frames. Call in the same order each time.
    fn make_room(&mut self, id: PlayerId, r: Rect2, top: f32) -> f32 {
        let mut up = 0.0;
        // Each step clears at least one.
        for _ in 0..self.taken.len() {
            let here = Rect2::new(r.position - v2(0.0, up), r.size);
            let Some(other) = self.taken.iter().find(|t| t.intersects(here)) else { break };
            up = r.end().y - other.position.y + 1.0;
        }
        if r.position.y - up < top {
            up = 0.0;
        }
        self.taken.push(Rect2::new(r.position - v2(0.0, up), r.size));
        let lift = self.lifts.entry(id).or_insert(up);
        *lift += (up - *lift) * self.follow;
        *lift
    }

    pub fn update(&mut self, dt: f32) {
        self.taken.clear();
        self.follow = 1.0 - (-18.0 * dt).exp();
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
            bubble(b, &xf, e.emote);
        }
    }
}

/// Emotes by number, 100 to the 20 pixels that they reach.
const EMOTE_ART: [&str; EMOTES as usize] = [
    // Laughing until it leaks
    "Gy 0 -92 60 -74 90 -30 92 26 60 76 0 94 -58 78 -92 28 -90 -30 -58 -76; d_,17;
     pk,6 -62 4 62 4 48 48 0 70 -48 48; pw -50 9 -8 9 -8 26 -44 26; pw 2 9 50 9 44 26 2 26; op 6 54 26 10;
     sk,15 -62 -48 -28 -28 -62 -12; sk,15 62 -48 28 -28 62 -12; Gb 78 -26 96 0 82 14 68 2; Gb -78 -26 -68 2 -82 14 -96 0",
    // A heart that has been stapled
    "Pp,14 0 -44 28 -78 68 -78 96 -44 92 0 0 94 -92 0 -96 -44 -68 -78 -28 -78; d_,17; sk,11 8 -48 -12 -18 16 6 -6 40;
     sw,10 -26 -26 12 -34; sw,10 -14 16 26 10; cw,12 -74 -22 -66 -46 -46 -56",
    // Furious
    "Pr,3 0 -96 28 -72 60 -84 68 -48 96 -34 84 2 98 38 64 50 50 86 14 76 -20 96 -44 74 -82 66 -76 28 -98 2 -78 -30 -80 -66 -42 -66; d_,17;
     sk,18 -56 -40 -14 -16; sk,18 56 -40 14 -16; ow -32 0 13 13; ow 32 0 13 13; ok -28 2 6 6; ok 28 2 6 6; pk,4 -44 28 44 28 44 58 -44 58; sw,7 -34 43 34 43; sk,5 -18 32 -18 54; sk,5 0 32 0 54; sk,5 18 32 18 54",
    // Wow
    "Gy 0 -92 60 -74 90 -30 92 26 60 76 0 94 -58 78 -92 28 -90 -30 -58 -76; d_,17;
     ow -34 -28 24 28; ow 34 -28 24 28; ak,8 -34 -28 24 28 0 360; ak,8 34 -28 24 28 0 360; ok -34 -26 8 9; ok 34 -26 8 9; ok 0 42 24 32; op 0 58 14 11",
    // In tears, and more than a few
    "Gb 0 -92 60 -74 90 -30 92 26 60 76 0 94 -58 78 -92 28 -90 -30 -58 -76; d_,17; sk,14 -62 -30 -18 -44; sk,14 62 -30 18 -44;
     ak,13 -40 -18 18 14 0 180; ak,13 40 -18 18 14 0 180; pw,8 -56 6 -26 6 -24 88 -58 72; pw,8 56 6 26 6 24 88 58 72; ck,14 -18 52 0 38 18 52",
    // What?
    "Cy,30 -44 -42 -26 -80 22 -84 46 -50 28 -16 0 6 0 32; Oy 0 78 18 18; d_,12",
    // The real thing, nearly: a star of tin
    "Ty 0 8 104 50; d_,17; cw,11 -58 -18 -28 -24 -10 -56; sk,9 34 30 50 48; sk,9 24 44 38 62",
    // Dead, laughing
    "Pw,24 -86 -10 -76 -66 -34 -94 34 -94 76 -66 86 -10 66 40 46 48 44 90 -44 90 -46 48 -66 40; d_,17;
     ok -36 -16 22 24; ok 36 -16 22 24; pk 0 16 14 38 -14 38; sk,9 -20 62 -20 88; sk,9 0 62 0 88; sk,9 20 62 20 88; sk,8 18 -90 8 -66 24 -52",
];

fn emote_ink(letter: u8) -> Color {
    rgb(match letter {
        b'y' => colors::YELLOW,
        b'p' => colors::PINK,
        b'r' => 0xf0322f,
        b'b' => 0x4fb4e0,
        b'w' => colors::PAPER_WHITE,
        _ => INK,
    })
}

/// What somebody says, about 35 pixels around the origin of `xf`: a scrap of paper, torn off.
pub fn bubble(b: &mut Brush, xf: &Xf, emote: u8) {
    const SCRAP: &str = "Pw,3 -84 -78 -30 -86 26 -80 84 -88 94 -30 86 10 95 60 44 74 -8 68 -62 124 -52 70 -92 64 -86 8 -96 -34;
        pc -90 40 -58 44 -20 58 20 56 64 64 44 73 -8 67 -51 69 -91 63; dc,10";
    let xf = xf.scale(34.0, 34.0);
    let scrap = Stencil::of(SCRAP);
    b.hull(&scrap, &xf.moved(v2(3.0, 4.0)), 34.0, 0.1, fade(rgb(INK), 0.35));
    b.stamp(&scrap, &xf, 34.0, |letter| match letter {
        b'c' => rgb(0xd9cdb2),
        l => emote_ink(l),
    });
    icon(b, &xf.shift(v2(0.0, -0.08)).scale(1.0 / 34.0, 1.0 / 34.0), emote);
}

/// A small face or symbol, about 40 px wide around the origin of `xf`.
pub fn icon(b: &mut Brush, xf: &Xf, emote: u8) {
    let art = EMOTE_ART[(emote as usize).min(EMOTE_ART.len() - 1)];
    b.stamp(&Stencil::of(art), &xf.scale(20.0, 20.0), 20.0, emote_ink);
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

impl Tags {
    /// Name, health and, for local players, ammunition, reload and pulse. `half` is half the size
    /// of the arena.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_status(
        &mut self,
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
        let size = if you { 0.5 } else { 0.44 };
        let wide = text.width(name, size) * 0.5 + 24.0;
        let room = Rect2::new(bar - v2(wide, 34.0), v2(2.0 * wide, 42.0));
        bar.y -= self.make_room(s.id, room, top + HUD_HEIGHT);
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
        let color =
            if blob.hp < 0.3 { lighter(color, 0.3 + 0.3 * (time * 9.0).sin()) } else { color };
        block(b, 0.0, blob.hp, color, 0.0);
        // Quarters, to read it at a glance.
        for k in 1..4 {
            let x = -w + 2.0 * w * k as f32 / 4.0;
            b.poly(&rect_points(bar + v2(x, 0.0), v2(1.1, h)), rgb(INK));
        }

        let name_at = bar - v2(0.0, 13.0);
        let edge = name_tag(b, text, name, name_at, size, blob.look, you);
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
            // A stencilled arrow: ink, paper, and the colour of the player.
            let at = v2(pos.x, y - 8.0 * fresh);
            let arrow = [(-11.0, -5.0), (-5.0, -5.0), (-5.0, -14.0), (5.0, -14.0), (5.0, -5.0)];
            let arrow: Vec<_> = (arrow.into_iter().chain([(11.0, -5.0), (0.0, 7.0)]))
                .map(|(x, y)| at + v2(x, y) * k)
                .collect();
            for (grow, c) in [(5.0, rgb(INK)), (2.8, rgb(colors::PAPER_WHITE)), (0.0, color)] {
                b.poly(&inset(&arrow, -grow), c);
            }
            if let Some(seat) = seat {
                let at = at - v2(0.0, 27.0 * k);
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
