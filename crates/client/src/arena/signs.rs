//! Lettering that belongs to the place: notices on large blocks, and tags on the wall behind.
//! Decoration, all of it, and out of the way of whatever is going on.

use super::brush::*;
use super::layers::Layer;
use super::terrain::Terrain;
use crate::style::colors::{INK, PAPER};
use crate::style::fonts::{Fonts, Type, measure};
use std::f32::consts::PI;
use tumblefire_core::protocol::Theme;

const NOTICES: [&str; 6] =
    ["POST NO BILLS", "NO TUMBLING", "WET PAINT", "CONDEMNED", "MIND THE GAP", "NO REFUNDS"];
const TAGS: [&str; 5] = ["wobble", "no grip", "TMBL", "splat", "roll"];

/// On the larger platforms that never move. Call after the layer got its mesh.
pub fn notices(layer: &Layer, terrain: &Terrain, fonts: &Fonts) {
    let font = fonts.get(Type::Stencil);
    let arena = terrain.half;
    let mut next = (arena.x + terrain.pieces.len() as f32) as usize;
    for outline in terrain.still().filter(|o| o.len() == 4) {
        let (mid, half) = bounds(&outline);
        let upright = outline.iter().all(|&q| {
            distance_to(&rect_points(mid, half), q).0 > -0.5
                && ((q - mid).x.abs() - half.x).abs() < 0.5
        });
        if !upright || half.x < 60.0 {
            continue;
        }
        // Upwards on walls.
        let wall = half.y > half.x * 1.6;
        let (tall, rot) = if wall { (half.x, -PI / 2.0) } else { (half.y, 0.0) };
        if tall < 34.0 {
            continue;
        }
        let word = NOTICES[next % NOTICES.len()];
        next += 1;
        // Only where the screen shows it.
        let (top, low) = (mid.y - half.y, (mid.y + half.y).min(arena.y));
        let (left, right) = ((mid.x - half.x).max(-arena.x), (mid.x + half.x).min(arena.x));
        let room = if wall { low - top - 40.0 } else { right - left - 20.0 };
        let size = (tall * 0.8).min(58.0);
        let width = measure(font, word, size);
        if width > room * 0.9 {
            continue;
        }
        let shift = (hash(next as u32 * 7) - 0.5) * (room - width - 20.0).max(0.0);
        let at = v2((left + right) * 0.5, (top + low) * 0.5 + if wall { 0.0 } else { 9.0 });
        let at = at + dir(rot) * shift;
        // Not across an edge, nor below the panel with somebody's health.
        let frame = Xf::new(at, rot).all(&rect_points(v2(0.0, 0.0), v2(width, size) * 0.5));
        let covered = at.x - width * 0.5 < 400.0 - arena.x && at.y > 400.0;
        if covered || frame.iter().any(|&q| distance_to(&outline, q).0 > -8.0) {
            continue;
        }
        layer.letters(font, word, at, rot, size, fade(rgb(PAPER), 0.8));
    }
}

/// Two tags low on the wall behind the arena, half worn off.
pub fn tags(layer: &Layer, theme: Theme, fonts: &Fonts) {
    let seed = theme as u32 * 71 + 5;
    layer.show(&Brush::default());
    for (i, x) in [-560.0, 380.0].into_iter().enumerate() {
        let tag = TAGS[(seed as usize + i * 2) % TAGS.len()];
        let at = v2(x + 160.0 * hash(seed + i as u32), 250.0 + 60.0 * hash(seed + 3));
        let tilt = -0.14 + 0.1 * i as f32;
        layer.letters(fonts.get(Type::Wall), tag, at, tilt, 150.0, fade(rgb(INK), 0.3));
    }
}
