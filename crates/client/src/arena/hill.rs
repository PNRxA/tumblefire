//! What the modes add to the arena: the hill and its flag, the bomb and its fuse, lives, and team
//! colours on blobs.

use super::blob::Blob;
use super::brush::*;
use super::layers::Text;
use super::theme::*;
use crate::style::colors;
use crate::style::ink::gnawed;
use crate::ui::teams::{emblem_points, team_color};
use crate::view::View;
use godot::builtin::{Color, Vector2};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tumblefire_core::TICK_RATE;
use tumblefire_core::protocol::*;

const NEUTRAL: u32 = colors::PAPER;
const BOMB_FLASH: f32 = 0.45;

/// How far a colour strip runs along the outline of a closed shape, for marching dashes.
fn dashes(b: &mut Brush, corners: &[Vector2], dash: f32, shift: f32, width: f32, color: Color) {
    let period = dash * 1.8;
    let mut at = -(shift.rem_euclid(period));
    for (i, &from) in corners.iter().enumerate() {
        let to = corners[(i + 1) % corners.len()];
        let (len, way) = (from.distance_to(to), (to - from).normalized_or_zero());
        let mut n = 0;
        for x in steps(at, len, period) {
            let (s, e) = (x.max(0.0), (x + dash).min(len));
            if e - s > 1.0 {
                b.line(from + way * s, from + way * e, width, color);
            }
            n += 1;
        }
        at += n as f32 * period - len;
    }
}

/// Which colour stands for a side.
fn side_color(side: Side, blobs: &BTreeMap<PlayerId, Blob>, view: &View) -> Color {
    match side {
        Side::Team(t) => team_color(t),
        Side::Player(id) => blobs
            .get(&id)
            .map(|b| b.look.color)
            .or_else(|| view.roster.get(&id).map(player_color))
            .unwrap_or(rgb(NEUTRAL)),
    }
}

/// The hill: a lit-up zone in the colour of whoever has it, and a flag with the time held.
/// `back` is behind platforms.
#[allow(clippy::too_many_arguments)]
pub fn paint_hill(
    view: &View,
    objective: &Objective,
    blobs: &BTreeMap<PlayerId, Blob>,
    t: f32,
    back: &mut Brush,
    dots: &mut Brush,
    main: &mut Brush,
    glow: &mut Brush,
    over: &mut Brush,
    text: &mut Text,
) {
    let Some(zone) = view.setup.hill else { return };
    let (owner, contested, held) = match objective {
        Objective::Hill { owner, contested, held } => (*owner, *contested, held.as_slice()),
        _ => (None, false, &[][..]),
    };
    let (at, half) = (px(zone.pos), px(zone.half));
    let color = owner.map_or(rgb(NEUTRAL), |s| side_color(s, blobs, view));
    let shown = if contested { mix(rgb(colors::RED), rgb(0xffffff), 0.12) } else { color };
    let busy = owner.is_some() || contested;
    let beat = 0.5 + 0.5 * (t * if contested { 11.0 } else { 3.0 }).sin();

    // Sprayed from the ground up: dots over a thin coat.
    let area = rect_points(at, half);
    let strong = if busy { 0.8 } else { 0.5 };
    let top = at.y - half.y;
    back.poly(&area, fade(shown, if busy { 0.2 } else { 0.12 }));
    dots.poly_with(&area, |p| {
        let up = ((p.y - top) / (2.0 * half.y)).clamp(0.0, 1.0);
        fade(shown, 0.04 + strong * up)
    });
    if contested {
        // Warning tape across it.
        let step = 74.0;
        let shift = (t * 60.0).rem_euclid(step);
        for x in steps(-half.x - 2.0 * half.y + shift, half.x, step) {
            let stripe = [
                at + v2(x, half.y),
                at + v2(x + step * 0.5, half.y),
                at + v2(x + step * 0.5 + 2.0 * half.y, -half.y),
                at + v2(x + 2.0 * half.y, -half.y),
            ];
            let inside = clip(&stripe, &area);
            if inside.len() > 2 {
                back.poly(&inside, fade(rgb(colors::YELLOW), 0.34 + 0.12 * beat));
            }
        }
    }
    glow.glow(at + v2(0.0, half.y), half.x * 1.25, fade(shown, 0.2 + 0.12 * beat));
    let march = t * if busy { 46.0 } else { 18.0 };
    dashes(main, &area, 30.0, march, 12.0, rgb(INK));
    dashes(main, &area, 30.0, march, 6.5, shown);
    // The corners are painted on, and stay.
    for (i, &q) in area.iter().enumerate() {
        let to = |p: Vector2| (p - q).normalized_or_zero() * 34.0;
        let corner = [q + to(area[(i + 3) % 4]), q, q + to(area[(i + 1) % 4])];
        main.polyline(&corner, 17.0, rgb(INK));
        main.polyline(&corner, 10.0, shown);
    }

    // The flag.
    let foot = at + v2(0.0, half.y);
    let tip = v2(at.x, at.y - half.y - 34.0);
    for (w, c) in [(13.0, rgb(INK)), (7.0, rgb(colors::PAPER_EDGE))] {
        main.line(foot, tip, w, c);
    }
    let cloth: Vec<Vector2> = (0..=8)
        .map(|i| (i as f32 / 8.0, -1.0))
        .chain((0..=8).rev().map(|i| (i as f32 / 8.0, 1.0)))
        .map(|(u, side)| {
            let wave = (t * 6.0 - u * 5.0).sin() * 5.0 * u;
            tip + v2(6.0 + u * 78.0, 26.0 + side * (22.0 - 5.0 * u) + wave)
        })
        .collect();
    // Its outer end has seen a few winds.
    let mut cloth = cloth;
    cloth.insert(9, tip + v2(66.0, 28.0 + (t * 6.0 - 5.0).sin() * 5.0));
    let hub = tip + v2(36.0, 26.0);
    main.star(hub, &inset(&cloth, -4.5), rgb(INK), rgb(INK));
    main.star(hub, &cloth, shown, shown);
    let sign = tip + v2(42.0, 26.0 + (t * 6.0 - 2.5).sin() * 2.5);
    match owner {
        Some(Side::Team(team)) => paint_emblem(main, sign, 12.0, team, rgb(INK)),
        _ => paint_crown(main, sign + v2(0.0, 2.0), 13.0, rgb(INK), rgb(INK)),
    }
    main.circle(tip, 9.0, rgb(INK));
    main.circle(tip, 5.5, rgb(colors::YELLOW));

    // How long the leader (or whoever is on it) has held it.
    let goal = view.setup.hold_ticks.max(1) as f32;
    let best = held.iter().max_by_key(|h| h.1).map(|h| h.0);
    let Some(side) = owner.or(best) else {
        // That it is contested, the line at the top of the screen says.
        if !contested {
            text.label("THE HILL", tip - v2(0.0, 22.0), 0.7, lighter(shown, 0.3));
        }
        return;
    };
    let ticks = held.iter().find(|h| h.0 == side).map_or(0, |h| h.1) as f32;
    let c = side_color(side, blobs, view);
    let bar = tip - v2(0.0, 30.0);
    let w = 92.0;
    over.rough(&rect_points(bar, v2(w + 6.0, 14.0)), 3.0, 5, rgb(INK));
    over.poly(&rect_points(bar, v2(w, 7.5)), rgb(colors::NIGHT));
    let done = (ticks / goal).min(1.0);
    if done > 0.01 {
        over.poly(&rect_points(bar - v2(w * (1.0 - done), 0.0), v2(w * done, 7.5)), c);
    }
    let label = format!("{:.1} / {:.0}", ticks / TICK_RATE as f32, goal / TICK_RATE as f32);
    let c = if contested { lighter(rgb(colors::RED), 0.5 * beat) } else { Color::WHITE };
    text.label(&label, bar - v2(0.0, 19.0), 0.62, c);
}

/// The bomb in the hands of its carrier. Its fuse can be read from anywhere: a ring that burns
/// down around the blob, and the seconds above it. `total` is what the fuse started with.
#[allow(clippy::too_many_arguments)]
pub fn paint_bomb(
    blob: &Blob,
    seconds: f32,
    total: f32,
    own: bool,
    t: f32,
    back: &mut Brush,
    glow: &mut Brush,
    over: &mut Brush,
    text: &mut Text,
) {
    let left = (seconds / total.max(0.1)).clamp(0.0, 1.0);
    let hurry = 1.0 - left;
    // Ticks faster and faster.
    let rate = 1.4 + 9.0 * hurry * hurry;
    let beat = 0.5 + 0.5 * (t * rate * PI).sin();
    let hot = mix(rgb(0xffc93c), rgb(0xff2f2f), (hurry * 1.3).min(1.0));
    let (at, r) = (blob.pos, blob.radius);

    glow.glow(at, r * (2.6 + 1.2 * hurry + 0.6 * beat), fade(hot, 0.32 + 0.3 * hurry * beat));
    let ring = r + 24.0 + 5.0 * beat * hurry;
    let rim = mix(rgb(INK), rgb(0xe8261f), (hurry * 1.4 - 0.4).clamp(0.0, 1.0) * beat);
    over.ring(at, ring, 14.0, fade(rim, 0.85));
    over.arc(at, ring, 8.0, -FRAC_PI_2, -FRAC_PI_2 + TAU * left.max(0.004), hot);
    // The spark on the ring.
    let spark = at + dir(-FRAC_PI_2 + TAU * left) * ring;
    over.star(
        spark,
        &star_points(spark, 17.0 + 5.0 * beat, 7.0, 6, t * 5.0),
        Color::WHITE,
        rgb(0xffb52e),
    );
    glow.glow(spark, 40.0, fade(rgb(0xffb52e), 0.7));

    // Held up high, above the name.
    let size = 21.0 + 3.5 * beat * hurry;
    // The people here have a marker above their name as well.
    let above = if own { 146.0 } else { 96.0 };
    let hold = at + v2(0.0, -r - above - 3.0 * beat);
    let hold = if blob.pos.y < -230.0 - above { at + v2(0.0, r + 96.0) } else { hold };
    back.circle(hold, size + 3.0, fade(rgb(INK), 0.2));
    // A sticker like the blobs, so that it is seen in front of anything.
    over.circle(hold, size + 10.0, rgb(INK));
    over.circle(hold, size + 6.5, rgb(colors::PAPER_WHITE));
    over.circle(hold, size + 2.5, rgb(INK));
    let flash = if (t * rate).fract() < 0.5 && left < 0.5 { 1.0 } else { 0.0 };
    over.circle(hold, size, mix(rgb(colors::PANEL), rgb(0xff3b30), flash * 0.9));
    // A skull, badly sprayed, and a highlight.
    let bone = fade(rgb(colors::PAPER), 0.92);
    over.circle(hold + v2(0.0, 0.5), size * 0.42, bone);
    over.poly(&rect_points(hold + v2(0.0, size * 0.42), v2(size * 0.24, size * 0.2)), bone);
    for x in [-0.17, 0.17] {
        over.circle(hold + v2(x * size, size * 0.04), size * 0.13, rgb(INK));
    }
    over.arc(hold, size * 0.76, 4.0, PI * 1.05, PI * 1.4, fade(Color::WHITE, 0.8));
    let neck = hold + v2(size * 0.62, -size * 0.72);
    over.line(hold + v2(size * 0.4, -size * 0.5), neck, 9.0, rgb(INK));
    let burn = neck + v2(8.0, -9.0);
    over.line(neck, burn, 4.0, rgb(colors::PAPER_EDGE));
    over.star(burn, &star_points(burn, 12.0 + 4.0 * beat, 5.0, 5, -t * 7.0), Color::WHITE, hot);

    let digits = if seconds < 9.95 { format!("{seconds:.1}") } else { format!("{seconds:.0}") };
    let scale = (if own { 1.25 } else { 1.0 }) + 0.35 * hurry * beat;
    text.label(&digits, hold - v2(0.0, size + 18.0), scale, lighter(hot, 0.35));
}

/// The bomb on its way from one blob to another.
pub fn paint_pass(from: Vector2, to: Vector2, age: f32, over: &mut Brush, glow: &mut Brush) {
    if age > BOMB_FLASH {
        return;
    }
    let k = age / BOMB_FLASH;
    let (tail, head) = (from.lerp(to, k * k), from.lerp(to, (k * 2.5).min(1.0)));
    over.taper(tail, head, 10.0, 30.0 * (1.0 - k), fade(rgb(INK), 1.0 - k));
    over.taper(tail, head, 4.0, 20.0 * (1.0 - k), fade(rgb(0xffe25e), 1.0 - k));
    let burst = star_points(to, 56.0 + 110.0 * k, 42.0 + 90.0 * k, 13, 0.2);
    over.stroke(&burst, 16.0 * (1.0 - k) + 2.0, fade(rgb(INK), 1.0 - k), true);
    over.stroke(&burst, 9.0 * (1.0 - k), fade(rgb(0xff5a3c), 1.0 - k), true);
    glow.glow(to, 160.0, fade(rgb(0xffb52e), 0.8 * (1.0 - k)));
}

/// Behind the blob: a rim in the colour of its team.
pub fn paint_rim(blob: &Blob, team: u8, b: &mut Brush) {
    let r = blob.radius * Blob::RIM;
    b.circle(blob.pos, r + 8.5, rgb(INK));
    b.circle(blob.pos, r + 6.0, team_color(team));
}

pub fn paint_emblem(b: &mut Brush, at: Vector2, r: f32, team: u8, color: Color) {
    let points: Vec<Vector2> = emblem_points(team, r).iter().map(|p| *p + at).collect();
    if team % 4 == 3 {
        b.star(at, &points, color, color);
    } else {
        b.poly(&points, color);
    }
}

/// The emblem with a dark edge, for small sizes on any background.
pub fn paint_badge(b: &mut Brush, at: Vector2, r: f32, team: u8) {
    paint_emblem(b, at, r * 1.45, team, rgb(INK));
    paint_emblem(b, at, r, team, team_color(team));
}

pub fn paint_crown(b: &mut Brush, at: Vector2, r: f32, color: Color, edge: Color) {
    let shape = |k: f32, grow: f32| -> Vec<Vector2> {
        [
            (-1.0, 0.7),
            (-1.15, -0.55),
            (-0.5, 0.05),
            (0.0, -0.95),
            (0.5, 0.05),
            (1.15, -0.55),
            (1.0, 0.7),
        ]
        .iter()
        .map(|&(x, y)| at + v2(x, y) * r * k + v2(0.0, grow))
        .collect()
    };
    if edge != color {
        b.stroke(&shape(1.0, 0.0), r * 0.42, edge, true);
    }
    // Fans from the bottom middle, as it is not convex.
    let points = shape(1.0, 0.0);
    let base = at + v2(0.0, r * 0.7);
    for pair in points.windows(2) {
        b.poly(&[base, pair[0], pair[1]], color);
    }
}

/// Lives left, as small hearts in a row.
pub fn paint_lives(b: &mut Brush, at: Vector2, left: u8, of: u8) {
    let n = left.max(of).min(8);
    for i in 0..n {
        let c = at + v2((i as f32 - (n - 1) as f32 * 0.5) * 15.0, 0.0);
        let heart = |b: &mut Brush, r: f32, color: Color| {
            for x in [-0.45, 0.45] {
                b.circle(c + v2(x * r, -0.2 * r), r * 0.58, color);
            }
            b.poly(
                &[c + v2(-r, 0.05 * r), c + v2(0.0, -0.4 * r), c + v2(r, 0.05 * r), c + v2(0.0, r)],
                color,
            );
        };
        heart(b, 9.5, rgb(INK));
        heart(b, 6.2, if i < left { rgb(0xff5a6e) } else { rgb(colors::GREY) });
    }
}

/// Something somebody says, next to their blob. `half` is half the size of the arena.
pub fn paint_speech(
    blob: &Blob,
    words: &str,
    age: f32,
    half: Vector2,
    b: &mut Brush,
    text: &mut Text,
) {
    let k = (age / 0.18).min(1.0);
    let grow = 1.0 + 2.7 * (k - 1.0).powi(3) + 1.7 * (k - 1.0).powi(2);
    let grow = grow * ((SPEECH_LIFE - age) * 7.0).clamp(0.0, 1.0);
    let w = text.width(words, 0.55) * 0.5 + 20.0;
    let mut at = blob.pos + v2(0.0, -blob.radius - 96.0);
    if at.y < -half.y + 130.0 {
        at.y = blob.pos.y + blob.radius + 96.0;
    }
    at.x = at.x.clamp(-half.x + w + 14.0, half.x - w - 14.0);
    let xf = Xf::at(at).scale(grow, grow);
    let up = if at.y < blob.pos.y { 1.0 } else { -1.0 };
    let lean = (blob.pos.x - at.x).clamp(-w + 30.0, w - 30.0);
    let tail = [v2(lean - 13.0, 16.0 * up), v2(lean + 13.0, 16.0 * up), v2(lean, 44.0 * up)];
    let panel = rect_points(v2(0.0, 0.0), v2(w, 23.0));
    let paper = rgb(colors::PAPER);
    b.poly(&xf.all(&inset(&panel, -4.5)), rgb(INK));
    b.stroke(&xf.all(&tail), 9.0, rgb(INK), true);
    b.star(xf.origin(), &xf.all(&gnawed(&panel, 2.5, 14.0, words.len() as u32)), paper, paper);
    b.poly(&xf.all(&tail), paper);
    if grow > 0.8 {
        text.plain(words, at + v2(0.0, 8.0), 0.55, rgb(INK));
    }
}
pub const SPEECH_LIFE: f32 = 3.2;

#[cfg(test)]
mod tests {
    use super::*;

    /// All corners of the dashes along a square.
    fn dashed(half: f32, shift: f32) -> Vec<Vector2> {
        let mut b = Brush::default();
        dashes(&mut b, &rect_points(v2(0.0, 0.0), v2(half, half)), 30.0, shift, 2.0, Color::WHITE);
        b.points
    }

    #[test]
    fn dashes_go_all_the_way_around() {
        for shift in [0.0, 20.0, 1234.5] {
            let points = dashed(200.0, shift);
            for side in [v2(0.0, -200.0), v2(200.0, 0.0), v2(0.0, 200.0), v2(-200.0, 0.0)] {
                // Never more than a gap from one to the next.
                for k in -8..=8 {
                    let at = side + v2(-side.y, side.x) * (k as f32 / 8.0);
                    let near = points.iter().map(|p| p.distance_to(at)).fold(f32::MAX, f32::min);
                    assert!(near < 27.0, "{near} at {at} for {shift}");
                }
            }
        }
    }

    /// There is no such hill, but there would be no end to it either.
    #[test]
    fn outlines_come_to_an_end() {
        for half in [1e7, 1e30, f32::MAX, f32::INFINITY, f32::NAN] {
            assert!(dashed(half, 5.0).len() < 1_000_000, "{half}");
        }
    }
}
