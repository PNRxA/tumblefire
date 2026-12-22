//! What a platform is built from. Concrete stays where it is; steel girders move; warning paint
//! all over lets people through; boards will not hold for long; bricks can be knocked out.

use super::brush::*;
use super::dressing;
use super::theme::{INK, Palette};
use crate::style::surfaces::{self as surface, Top};
use godot::builtin::{Color, Vector2};
use tumblefire_core::protocol::*;

/// A platform in local coordinates; `rot` of the definition decides which edges are on top. For
/// a layer with the shader [`crate::style::finish::Pass::Concrete`].
pub fn platform(s: &StaticDef, moves: bool, p: &Palette, seed: u32) -> Brush {
    let mut b = Brush::default();
    let raw = outline(&s.shape);
    let ball = matches!(s.shape, Shape::Ball { .. });
    if s.one_way {
        come_through(&mut b, &raw, s.rot);
    }
    b.rough(&raw, if ball { 0.5 } else { 2.0 }, seed * 17, p.line);
    let inner = inset(&raw, 3.6);
    if inner.len() < 3 {
        return b;
    }
    let (_, half) = bounds(&inner);
    if s.brick.is_some() {
        if p.theme == Theme::Candy {
            surface::chocolate(&mut b, &inner, s.rot, seed);
        } else {
            surface::bricks(&mut b, &inner, s.rot, rgb(0xa8685a), seed);
        }
        return b;
    }
    if s.crumble.is_some() && p.theme == Theme::Cloudtop {
        cloud(&mut b, &raw, s.rot, seed);
        return b;
    }
    if s.crumble.is_some() {
        surface::planks(&mut b, &inner, s.rot, 34.0, seed);
        surface::cracks(&mut b, &inner, s.rot, (half.x / 30.0).ceil() as u32, 3.4, seed);
        return b;
    }
    if s.one_way {
        surface::warning_steel(&mut b, &raw, &inner, s.rot, 13.0);
        return b;
    }
    if moves {
        surface::girder(&mut b, &raw, &inner, s.rot);
        return b;
    }

    surface::concrete(&mut b, &inner, s.rot);
    let boxy = raw.len() == 4;
    if boxy && half.x > 90.0 {
        surface::joints(&mut b, &inner, 200.0);
    }
    let cracks = (half.x * half.y / 9000.0) as u32;
    surface::cracks(&mut b, &inner, s.rot, cracks.clamp(1, 9), 2.8, seed);
    if boxy && half.y > 26.0 {
        surface::holes(&mut b, &inner, (half.x / 170.0).ceil() as u32, seed);
    }
    let (paint, light) = match s.surface {
        Surface::Normal => (p.cap, p.cap_light),
        Surface::Ice => (rgb(0x4fb6e8), rgb(0xe2f7ff)),
        Surface::Rubber => (rgb(0xff5fae), rgb(0xffd0e6)),
    };
    for (i, top) in surface::tops(&raw, s.rot).iter().enumerate() {
        surface::coat(&mut b, top, paint, light, seed + i as u32 * 7);
        match s.surface {
            Surface::Normal => {
                // Where nothing else has settled, weeds do.
                if matches!(p.theme, Theme::Dusk | Theme::Desert | Theme::Foundry | Theme::Lagoon) {
                    surface::weeds(&mut b, top, seed);
                }
                dressing::trim(&mut b, top, p.theme, seed);
            }
            Surface::Rubber => surface::studs(&mut b, top, light),
            Surface::Ice => glare(&mut b, top, seed),
        }
    }
    b
}

/// Chevrons below a deck: "you can come through here".
fn come_through(b: &mut Brush, raw: &[Vector2], rot: f32) {
    let (mid, half) = bounds(raw);
    let up = if Xf::new(v2(0.0, 0.0), rot).vec(v2(0.0, -1.0)).y <= 0.0 { -1.0 } else { 1.0 };
    let n = ((half.x * 2.0) / 46.0).max(1.0) as i32;
    let color = fade(rgb(crate::style::colors::YELLOW), 0.6);
    for i in 0..n {
        let x = mid.x - half.x + half.x * 2.0 * (i as f32 + 0.5) / n as f32;
        let y = mid.y - up * (half.y + 17.0);
        b.line(v2(x - 8.0, y - up * 6.0), v2(x, y), 4.0, color);
        b.line(v2(x + 8.0, y - up * 6.0), v2(x, y), 4.0, color);
    }
}

/// A cloud cut out of card, nailed to a board. Only its flat top holds anybody, so everything that
/// is round hangs below that.
fn cloud(b: &mut Brush, raw: &[Vector2], rot: f32, seed: u32) {
    let (mid, half) = bounds(raw);
    let up = if Xf::new(v2(0.0, 0.0), rot).vec(v2(0.0, -1.0)).y <= 0.0 { -1.0 } else { 1.0 };
    let n = (half.x / 24.0).ceil().max(2.0) as u32;
    let (shade, card) = (rgb(0xb9c2c9), rgb(0xf0f1ec));
    for (grow, lift, c) in [(4.0, 0.0, rgb(INK)), (0.0, 0.0, shade), (-4.0, -4.0, card)] {
        for i in 0..=n {
            let k = i as f32 / n as f32 * 2.0 - 1.0;
            let r = 13.0 + 9.0 * hash(seed + i) * (1.0 - k * k * 0.6);
            let at = mid + v2(k * (half.x - 13.0), -up * (half.y - 2.0 - lift));
            // Nothing may stick out above the edge.
            let edge = mid.y + up * (half.y - 1.0);
            b.poly(&clip_half(&circle_points(at, r + grow), v2(0.0, edge), v2(0.0, up)), c);
        }
    }
    b.poly(raw, rgb(INK));
    let inner = inset(raw, 3.6);
    b.poly(&inner, card);
    surface::cracks(b, &inner, rot, (half.x / 40.0).ceil() as u32, 3.0, seed);
    for x in [-0.8, 0.0, 0.8] {
        b.circle(mid + v2(x * half.x, 0.0), 2.6, rgb(INK));
    }
}

/// Short slanted streaks: slippery.
fn glare(b: &mut Brush, top: &Top, seed: u32) {
    for i in 0..(top.len / 46.0) as u32 {
        let x = 16.0 + (top.len - 32.0) * hash(seed * 7 + i);
        b.line(top.at(x, -7.0), top.at(x + 9.0, -13.0), 3.0, fade(Color::WHITE, 0.8));
    }
}
