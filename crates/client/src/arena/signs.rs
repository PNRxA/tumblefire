//! Lettering that belongs to the place: notices on large blocks. Tags are in [`super::dressing`].
//! Decoration, all of it, and out of the way of whatever is going on.

use super::brush::*;
use super::layers::Layer;
use super::terrain::Terrain;
use crate::style::colors::PAPER;
use crate::style::fonts::{Fonts, Type, measure};
use std::f32::consts::PI;
use tumblefire_core::protocol::Theme;

/// What the management wants to be known, wherever that is.
fn words(theme: Theme) -> [&'static str; 6] {
    match theme {
        Theme::Dusk => {
            ["POST NO BILLS", "MIND THE GAP", "NO TUMBLING", "NO REFUNDS", "WET PAINT", "CONDEMNED"]
        }
        Theme::Foundry => [
            "HOT. REALLY.",
            "HARD HATS OFF",
            "NO SMOKING NEAR FIRE",
            "MIND YOUR FINGERS",
            "BAY 13",
            "NO TUMBLING",
        ],
        Theme::Glacier => [
            "KEEP SHUT",
            "SLIPPERY WHEN WALL",
            "BAY 0",
            "NO LICKING",
            "COLD FEET EXIT",
            "HANDLE WITH MITTENS",
        ],
        Theme::Meadow => [
            "KEEP OFF THE GRASS",
            "NO PICNIC",
            "WET PAINT",
            "DO NOT FEED THE BLOBS",
            "NO TUMBLING",
            "FRESH AIR",
        ],
        Theme::Neon => [
            "NO DANCING",
            "GATE B, PROBABLY",
            "LOAD ZONE",
            "EXIT SOLD OUT",
            "NO REFUNDS",
            "MIND THE BASS",
        ],
        Theme::Desert => {
            ["LAST GAS", "NO WATER", "BEWARE OF SAND", "NO REFUNDS", "THIS WAY OUT", "CONDEMNED"]
        }
        Theme::Lagoon => {
            ["NO DIVING", "NO MOORING", "WET", "BERTH 7", "NO FISHING FOR HELP", "MIND THE EEL"]
        }
        Theme::Orbit => [
            "THIS SIDE UP",
            "NO STEP",
            "AIR INSIDE",
            "AIRLOCK, KNOCK FIRST",
            "MIND THE VOID",
            "BAY 7",
        ],
        Theme::Cloudtop => {
            ["NO STEP", "NO REFUNDS", "GATE CLOSED", "MIND THE SKY", "NO PARACHUTES", "FALL HERE"]
        }
        Theme::Carnival => [
            "ADMIT ONE",
            "NO REFUNDS",
            "YOU MUST BE THIS ROUND",
            "DO NOT FEED CLOWNS",
            "RING 1",
            "STAFF ONLY",
        ],
        Theme::Candy => [
            "DO NOT EAT",
            "BRUSH TWICE",
            "WET ICING",
            "NO LICKING",
            "MAY CONTAIN NUTS",
            "NO SECONDS",
        ],
        Theme::Fungus => {
            ["DO NOT EAT", "KEEP DAMP", "NOT A SALAD", "NO TUMBLING", "CONDEMNED", "SPORES ONLY"]
        }
        Theme::Playroom => {
            ["THIS SIDE UP", "TIDY UP", "NOT A TOY", "NAP ZONE", "AGES 3+", "NO TUMBLING"]
        }
    }
}

/// On the larger platforms that never move. Call after the layer got its mesh.
pub fn notices(layer: &Layer, terrain: &Terrain, theme: Theme, fonts: &Fonts) {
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
        let word = words(theme)[next % 6];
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
        // Not across an edge, nor below the panels in the corners and the line between them.
        let frame = Xf::new(at, rot).all(&rect_points(v2(0.0, 0.0), v2(width, size) * 0.5));
        let (near, far) = (at.x.abs() - width * 0.5, at.x.abs() + width * 0.5);
        let covered = far > arena.x - 400.0 && at.y > 400.0 || near < 230.0 && at.y > 430.0;
        if covered || frame.iter().any(|&q| distance_to(&outline, q).0 > -8.0) {
            continue;
        }
        layer.letters(font, word, at, rot, size, fade(rgb(PAPER), 0.8));
    }
}
