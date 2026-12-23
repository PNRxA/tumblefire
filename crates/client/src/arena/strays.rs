//! Whoever has left the picture: a bill at the edge of the screen says who it is, where, how far
//! away, and how long they have to come back. The rule itself is [`MapDef::astray`].

use super::blob::Blob;
use super::brush::*;
use super::layers::Text;
use super::tags::HUD_HEIGHT;
use super::theme::*;
use crate::style::colors;
use crate::style::ink::{corners, gnawed, mark, stripes};
use crate::view::{Frame, View};
use godot::builtin::{Color, Rect2, Vector2};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, TAU};
use tumblefire_core::DT;
use tumblefire_core::protocol::*;

/// From the edge of the arena to the middle of a sticker.
const INSET: f32 = 50.0;
const STICKER: f32 = 29.0;
/// Between stickers at the same edge.
const GAP: (f32, f32) = (130.0, 94.0);
/// What is in the lower corners of the screen: health, and the state of the connection.
const CORNERS: f32 = 82.0;

#[derive(Default)]
pub struct Strays {
    /// When each of them went over the side line, in ticks.
    since: BTreeMap<PlayerId, f64>,
    /// How far stickers have moved along their edge to make room for others.
    nudges: BTreeMap<PlayerId, f32>,
}

/// One of them.
#[derive(Clone, Copy, Debug)]
struct Stray {
    id: PlayerId,
    pos: Vector2,
    /// The edge that they are beyond, seen from the middle.
    out: Vector2,
    /// Where the sticker goes, before making room.
    at: Vector2,
    /// Metres from the edge of the picture.
    away: f32,
    /// Seconds to come back in, once over the line.
    left: Option<f32>,
}

impl Strays {
    pub fn clear(&mut self) {
        self.since.clear();
        self.nudges.clear();
    }

    /// Watches who goes over the line. The server does not say how long that has been, but does
    /// nothing else than count the ticks either.
    pub fn update(&mut self, view: &View, frame: &Frame) {
        let astray = |p: &&crate::view::PlayerView| p.state.alive() && view.map.def.astray(p.pos);
        let since = std::mem::take(&mut self.since);
        for p in frame.players.iter().filter(astray) {
            let id = p.state.id;
            let now = if view.is_local(id) { frame.own_tick } else { frame.tick };
            self.since.insert(id, since.get(&id).map_or(now, |&s| s.min(now)));
        }
    }

    fn left(&self, id: PlayerId, now: f64) -> Option<f32> {
        let gone = (now - self.since.get(&id)?).max(0.0) as f32 * DT;
        Some((MapDef::SIDE_SECONDS - gone).max(0.0))
    }

    /// `half` is half the size of the arena, and `follow` how much of the way to their place
    /// stickers get in this frame.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        view: &View,
        frame: &Frame,
        blobs: &BTreeMap<PlayerId, Blob>,
        seats: &[(PlayerId, usize)],
        half: Vector2,
        follow: f32,
        b: &mut Brush,
        text: &mut Text,
    ) {
        let k = scale(half);
        let mut all: Vec<Stray> = vec![];
        for (&id, blob) in blobs.iter().filter(|b| b.1.alive) {
            let now = if view.is_local(id) { frame.own_tick } else { frame.tick };
            all.extend(stray(id, blob.pos, blob.radius, half, self.left(id, now)));
        }
        let shifts = make_room(&all, half);
        self.nudges.retain(|id, _| all.iter().any(|s| s.id == *id));
        for (s, &shift) in all.iter_mut().zip(&shifts) {
            let nudge = self.nudges.entry(s.id).or_insert(shift);
            *nudge += (shift - *nudge) * follow;
            s.at += v2(s.out.y.abs(), s.out.x.abs()) * *nudge;
        }
        // The people here come last, and so on top.
        all.sort_by_key(|s| view.is_local(s.id));
        for s in &all {
            let several = view.locals.len() > 1;
            let seat = seats.iter().find(|x| x.0 == s.id).filter(|_| several).map(|x| x.1);
            sticker(s, &blobs[&s.id], view.is_local(s.id), seat, k, b, text);
        }
    }
}

/// Arena pixels per pixel of the screen: everything is drawn that much larger, so that it is as
/// large on the screen in every arena, whatever its size and shape.
fn scale(half: Vector2) -> f32 {
    1.0 / super::fit(half)
}

fn stray(id: PlayerId, pos: Vector2, r: f32, half: Vector2, left: Option<f32>) -> Option<Stray> {
    let over = v2(pos.x.abs() - half.x, pos.y.abs() - half.y);
    if over.x.max(over.y) < r * 0.3 + 1.0 {
        return None;
    }
    let out = if over.x > 0.0 { v2(pos.x.signum(), 0.0) } else { v2(0.0, pos.y.signum()) };
    let (lo, hi) = room(half, out);
    let at = v2(pos.x.clamp(lo.x, hi.x), pos.y.clamp(lo.y, hi.y));
    let away = v2(over.x.max(0.0), over.y.max(0.0)).length() / PIXELS_PER_METRE;
    Some(Stray { id, pos, out, at, away, left })
}

/// Where the middle of a sticker for that edge can be: just inside of it, and along it wherever the
/// interface leaves room on the screen, which may show more than the arena.
fn room(half: Vector2, out: Vector2) -> (Vector2, Vector2) {
    let k = scale(half);
    let edge = half - Vector2::ONE * INSET * k;
    let seen = (super::SCREEN * 0.5 - Vector2::ONE * INSET) * k;
    let (top, bottom) = (HUD_HEIGHT * k - seen.y, seen.y - CORNERS * k * out.x.abs());
    if out.x != 0.0 {
        (v2(-edge.x, top), v2(edge.x, bottom))
    } else {
        (v2(-seen.x, top.max(-edge.y)), v2(seen.x, bottom.min(edge.y)))
    }
}

/// How far along its edge each of them has to move so that all can be read, in the same order.
fn make_room(all: &[Stray], half: Vector2) -> Vec<f32> {
    let k = scale(half);
    let mut shifts = vec![0.0; all.len()];
    for out in [v2(-1.0, 0.0), v2(1.0, 0.0), v2(0.0, -1.0), v2(0.0, 1.0)] {
        let (lo, hi) = room(half, out);
        let along = |p: Vector2| if out.x != 0.0 { p.y } else { p.x };
        let gap = k * if out.x != 0.0 { GAP.1 } else { GAP.0 };
        let mut row: Vec<usize> = (0..all.len()).filter(|&i| all[i].out == out).collect();
        // By where they really are: many may be in the same corner.
        row.sort_by(|&i, &j| along(all[i].pos).total_cmp(&along(all[j].pos)));
        let mut places: Vec<f32> = row.iter().map(|&i| along(all[i].at)).collect();
        for i in 1..places.len() {
            places[i] = places[i].max(places[i - 1] + gap);
        }
        // Those at the end are pushed back by it.
        let mut limit = along(hi);
        for p in places.iter_mut().rev() {
            *p = p.min(limit).max(along(lo));
            limit = *p - gap;
        }
        for (&i, p) in row.iter().zip(places) {
            shifts[i] = p - along(all[i].at);
        }
    }
    shifts
}

fn sticker(
    s: &Stray,
    blob: &Blob,
    you: bool,
    seat: Option<usize>,
    k: f32,
    b: &mut Brush,
    text: &mut Text,
) {
    let (at, r) = (s.at, STICKER * k);
    let ink = rgb(INK);
    let hurry = s.left.is_some_and(|l| l < 1.0);

    // The bill, with whatever has to be read, on the inner side.
    let away = format!("{:.0} m", s.away.max(1.0));
    let half =
        v2(if s.left.is_some() { 47.0 } else { 38.0 }, if s.left.is_some() { 34.0 } else { 19.0 });
    let half = half * k;
    let mid = if s.out.x != 0.0 {
        at - s.out * (r + half.x - 2.0 * k)
    } else {
        at - s.out * (r + half.y - 2.0 * k)
    };
    let bill = Rect2::new(mid - half, half * 2.0);
    let seed = s.id as u32 * 13 + 5;
    let paper = if hurry { rgb(colors::RED) } else { rgb(colors::PAPER) };
    let lettering = if hurry { rgb(colors::PAPER_WHITE) } else { ink };
    let rim = |grow: f32| corners(bill.grow(grow * k));
    if let Some(left) = s.left {
        // Barrier tape around it: out there is danger.
        b.poly(&rim(11.0), ink);
        b.poly(&rim(8.5), rgb(colors::YELLOW));
        stripes(b, &rim(8.5), 11.0 * k, ink);
        b.poly(&rim(1.5), ink);
        b.star(mid, &gnawed(&rim(0.0), 2.0, 12.0, seed), paper, paper);
        text.plain(&format!("{left:.1}"), mid + v2(0.0, 5.0 * k), 1.0 * k, lettering);
        text.plain(&away, mid + v2(0.0, 28.0 * k), 0.52 * k, lettering);
    } else {
        b.poly(&rim(3.5), ink);
        b.star(mid, &gnawed(&rim(0.0), 2.0, 12.0, seed), paper, paper);
        text.plain(&away, mid + v2(0.0, 9.0 * k), 0.6 * k, lettering);
    }

    // The sticker, whose arrow points at them.
    let to = (s.pos - at).try_normalized().unwrap_or(s.out);
    let side = v2(-to.y, to.x);
    let arrow =
        [at + to * (r + 19.0 * k), at + to * r * 0.35 + side * r, at + to * r * 0.35 - side * r];
    let backing = if you { rgb(colors::YELLOW) } else { rgb(colors::PAPER_WHITE) };
    b.poly(&inset(&arrow, -4.5 * k), ink);
    b.circle(at, r + 4.5 * k, ink);
    b.poly(&arrow, backing);
    b.circle(at, r, backing);
    if let Some(left) = s.left {
        // Burns down, like the fuse of the bomb.
        let share = left / MapDef::SIDE_SECONDS;
        b.ring(at, r - 3.0 * k, 7.5 * k, ink);
        let hot = rgb(colors::RED);
        b.arc(at, r - 3.0 * k, 5.0 * k, -FRAC_PI_2, -FRAC_PI_2 + TAU * share.max(0.004), hot);
    }
    b.circle(at, r - 7.0 * k, ink);
    b.circle(at, r - 9.0 * k, blob.look.color);
    mark(b, at, 11.5 * k, blob.look.mark, colors::lettering_on(blob.look.color));
    if let Some(seat) = seat {
        let up = if s.out.y < 0.0 { v2(-r - 22.0 * k, 8.0 * k) } else { v2(0.0, -r - 9.0 * k) };
        let color: Color = lighter(blob.look.color, 0.25);
        text.label(&format!("P{}", seat + 1), at + up, 0.55 * k, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: Vector2 = Vector2::new(960.0, 540.0);
    fn at(id: PlayerId, x: f32, y: f32) -> Option<Stray> {
        stray(id, v2(x, y), 30.0, HALF, None)
    }

    #[test]
    fn only_those_out_of_sight_get_one() {
        assert!(at(0, 0.0, 0.0).is_none() && at(0, 965.0, 0.0).is_none());
        let s = at(0, 1200.0, 100.0).unwrap();
        assert_eq!((s.out, s.at), (v2(1.0, 0.0), v2(960.0 - INSET, 100.0)));
        assert!((s.away - 4.0).abs() < 1e-3);
        let s = at(0, -100.0, -840.0).unwrap();
        assert_eq!(s.out, v2(0.0, -1.0));
        // Both at once is off the side.
        assert_eq!(at(0, -1000.0, -840.0).unwrap().out, v2(-1.0, 0.0));
    }

    #[test]
    fn they_make_room_for_each_other() {
        let all: Vec<Stray> = [(1100.0, 500.0), (1000.0, 510.0), (-1000.0, 505.0), (1400.0, 900.0)]
            .into_iter()
            .chain([(0.0, -800.0), (20.0, -700.0), (1050.0, 60.0)])
            .enumerate()
            .map(|(i, (x, y))| at(i as PlayerId, x, y).unwrap())
            .collect();
        let shifts = make_room(&all, HALF);
        let place = |i: usize| all[i].at + v2(all[i].out.y.abs(), all[i].out.x.abs()) * shifts[i];
        for (i, stray) in all.iter().enumerate() {
            let (p, (lo, hi)) = (place(i), room(HALF, stray.out));
            assert!(p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y, "{i}: {p:?}");
            for j in 0..i {
                let d = place(j) - p;
                assert!(d.x.abs() >= GAP.0 - 0.1 || d.y.abs() >= GAP.1 - 0.1, "{i} and {j}: {d:?}");
            }
        }
        assert_eq!(shifts[2], 0.0);
        assert_eq!(shifts[6], 0.0);
        // The lowest stays the lowest.
        assert!(place(3).y > place(1).y && place(1).y > place(0).y);
    }
    #[test]
    fn they_can_be_read_in_every_arena() {
        use tumblefire_core::maps::limits::{HALF_HEIGHT, HALF_WIDTH};
        let widths = [*HALF_WIDTH.start(), 12.0, 16.0, 24.0, *HALF_WIDTH.end()];
        let heights = [*HALF_HEIGHT.start(), 9.0, 12.0, *HALF_HEIGHT.end()];
        for (w, h) in widths.into_iter().flat_map(|w| heights.map(|h| (w, h))) {
            let half = px(tumblefire_core::Vec2 { x: w, y: h });
            // As large on the screen as in any other.
            let fit = crate::arena::fit(half);
            assert!((scale(half) * fit - 1.0).abs() < 1e-3);
            // All of a full room at the same place.
            for out in [v2(-1.0, 0.0), v2(1.0, 0.0), v2(0.0, -1.0), v2(0.0, 1.0)] {
                let pos = v2(out.x * (half.x + 200.0), out.y * (half.y + 200.0));
                let all: Vec<Stray> =
                    (0..8).map(|i| stray(i, pos, 30.0, half, None).unwrap()).collect();
                let shifts = make_room(&all, half);
                let along = v2(out.y.abs(), out.x.abs());
                let places: Vec<Vector2> =
                    all.iter().zip(&shifts).map(|(s, &by)| (s.at + along * by) * fit).collect();
                for p in &places {
                    assert!(p.x.abs() <= 960.0 - INSET + 0.1 && p.y <= 540.0 - INSET + 0.1);
                    assert!(p.y >= HUD_HEIGHT + INSET - 540.1, "{w} x {h}: {p:?}");
                    // Next to the edge, on the inside, unless the interface is there.
                    let inner = (half * fit - Vector2::ONE * INSET) * out;
                    let off = (*p - inner) * out;
                    assert!(off.x + off.y <= 0.1 && off.x + off.y >= -HUD_HEIGHT - 0.1);
                }
                let gap = if out.x != 0.0 { GAP.1 } else { GAP.0 };
                let close = places.windows(2).filter(|w| w[0].distance_to(w[1]) < gap - 0.1);
                assert_eq!(close.count(), 0, "{w} x {h}, {out:?}: {places:?}");
            }
        }
    }
}
