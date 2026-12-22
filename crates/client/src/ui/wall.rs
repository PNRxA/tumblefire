//! The street that the menus happen in: a wall with posters, whoever passes by, tags, and the
//! name of the game.

use super::Ctx;
use super::blob::{Pose, blob};
use super::kit::*;
use crate::arena::brush::{Brush, darker, fade};
use crate::style::colors::{CONCRETE, PINK, TAPE, YELLOW_LOW};
use crate::style::finish::{self, Baked, Pass};
use crate::style::ink::{corners, doodle, dots, scratches};
use crate::style::paper::{scrap, shifted, tape_strip};
use godot::classes::control::MouseFilter;
use godot::classes::{Control, TextureRect};
use godot::prelude::*;
use tumblefire_core::protocol::{PlayerLook, look};

/// Where the kerb begins.
const FLOOR: f32 = 1000.0;

/// Behind all pages when there is no game.
pub fn build(ctx: &Ctx, root: &Gd<Control>) -> Gd<Control> {
    let mut all = layer(root);
    // Nothing behind it should react to the mouse.
    all.set_mouse_filter(MouseFilter::STOP);
    let baked = Baked::new(&mut all.clone().upcast(), Pass::Wall, W as i32, H as i32);
    let mut wall = TextureRect::new_alloc();
    wall.set_texture(&baked.texture());
    wall.set_mouse_filter(MouseFilter::IGNORE);
    place(&all, &wall, rect(0.0, 0.0, W, H));
    sketch(ctx, &all, rect(0.0, 0.0, W, H), move |pen| {
        // One of the lamps has a loose contact.
        let t = time();
        let off = !finish::calm() && (t * 0.21).fract() > 0.6 && hash((t * 14.0) as u32) > 0.93;
        let light = if off { 0.86 } else { 1.0 };
        wall.set_self_modulate(Color::from_rgb(light, light, light));
        kerb(pen);
        passers_by(pen);
    });
    all
}

/// The same street without a shader, for those who draw their own background.
pub fn scenery(pen: &mut Pen) {
    pen.cached(&"plain wall", V2::ZERO, |b| {
        b.poly(&corners(rect(0.0, 0.0, W, H)), rgb(0x3a3230));
        for row in 0..16 {
            let y = row as f32 * 64.0;
            b.line(v2(0.0, y), v2(W, y), 3.0, fade(rgb(INK), 0.45));
            for i in 0..16 {
                let x = i as f32 * 128.0 + if row % 2 == 0 { 0.0 } else { 64.0 };
                b.line(v2(x, y), v2(x, y + 64.0), 3.0, fade(rgb(INK), 0.45));
            }
        }
        dots(b, rect(0.0, 300.0, W, 700.0), 20.0, fade(rgb(INK), 0.5), |_, y| y * 0.7);
    });
    kerb(pen);
    passers_by(pen);
}

fn kerb(pen: &mut Pen) {
    pen.cached(&"kerb", V2::ZERO, |b| {
        let ink = rgb(INK);
        let kerb = rect(-10.0, FLOOR, W + 20.0, 100.0);
        b.poly(&corners(kerb.grow(5.0)), ink);
        b.poly_with(&corners(kerb), |p| darker(rgb(CONCRETE), 0.1 + 0.5 * (p.y - FLOOR) / 100.0));
        for i in 0..13 {
            let x = i as f32 * 160.0;
            if i % 2 == 0 {
                b.poly(&corners(rect(x, FLOOR + 2.0, 158.0, 24.0)), rgb(YELLOW_LOW));
            }
            b.line(v2(x, FLOOR), v2(x, H), 3.0, fade(ink, 0.6));
        }
        scratches(b, rect(0.0, FLOOR, W, 78.0), 70, 3, fade(rgb(NIGHT), 0.7));
    });
}

/// Blobs going about their business.
fn passers_by(pen: &mut Pen) {
    let t = time();
    for i in 0..9u32 {
        let r = 26.0 + 18.0 * hash(i * 7 + 1);
        let speed = (30.0 + 50.0 * hash(i * 7 + 2)) * if i % 2 == 0 { 1.0 } else { -1.0 };
        let span = W + 300.0;
        let x = (hash(i * 7 + 3) * span + t * speed).rem_euclid(span) - 150.0;
        let period = 0.9 + 0.5 * hash(i * 7 + 4);
        let phase = (t / period + hash(i * 7 + 5)).fract();
        let height = 4.0 * phase * (1.0 - phase);
        let y = FLOOR - r - height * (20.0 + 90.0 * hash(i * 7 + 6));
        // Flat at the moment of touching the ground, stretched in flight.
        let squash = 0.78 + 0.32 * smooth(height * 5.0) - 0.06 * smooth(height * 1.2);
        let shadow = 1.0 - 0.55 * height;
        pen.ellipse(v2(x, FLOOR + 14.0), v2(r * shadow, 7.0), rgb(INK).with_alpha(0.55));
        let look = PlayerLook {
            color: i as u8,
            face: (i * 7 % 24) as u8,
            hat: (i * 5 + 1) as u8 % look::HATS,
            pattern: i as u8,
            ..Default::default()
        };
        let pose = Pose {
            look: v2(speed.signum() * 0.8, 0.4 - height),
            squash,
            tilt: speed.signum() * (phase - 0.5) * 0.35,
            blink: (t * 0.31 + hash(i)).fract() < 0.035,
            ..Default::default()
        };
        blob(pen, v2(x, y + r * (1.0 - squash.sqrt())), r, look, pose);
    }
}

/// What people did to the wall left and right of the main menu.
pub fn graffiti(pen: &mut Pen) {
    // The rule that nobody follows
    pen.at(v2(112.0, 505.0), -0.03, V2::ONE, |pen| {
        for (i, word) in ["POST", "NO", "BILLS"].into_iter().enumerate() {
            let at = v2(0.0, -62.0 + 62.0 * i as f32);
            pen.text(word, at, stencil(66.0, fade(rgb(PAPER), 0.86)));
        }
        pen.cached(&"crossed out", V2::ZERO, |b| {
            b.line(v2(-92.0, 78.0), v2(94.0, -74.0), 13.0, rgb(PINK));
            for x in [-40.0, 12.0, 60.0] {
                b.taper(v2(x, -x * 0.82), v2(x, 40.0 - x * 0.5), 7.0, 4.0, rgb(PINK));
            }
        });
    });
    // ... for example
    pen.at(v2(1818.0, 560.0), 0.055, V2::ONE, |pen| {
        let ink = rgb(INK);
        pen.cached(&"lost gravity", V2::ZERO, |b| {
            let r = rect(-89.0, -131.0, 178.0, 262.0);
            scrap(b, shifted(r, v2(7.0, 9.0)), 5.0, 8, fade(ink, 0.6));
            scrap(b, r, 7.0, 7, rgb(PAPER));
            let pic = rect(-72.0, -62.0, 144.0, 106.0);
            scrap(b, pic, 4.0, 3, ink);
            dots(b, pic.grow(-5.0), 11.0, rgb(YELLOW), |x, y| {
                (v2(x - 0.5, y - 0.5).length() * 1.5 - 0.3).max(0.0)
            });
            // An apple, not falling
            b.circle(v2(-10.0, -6.0), 21.0, rgb(PINK));
            b.circle(v2(10.0, -6.0), 21.0, rgb(PINK));
            b.line(v2(0.0, -20.0), v2(7.0, -39.0), 6.0, rgb(PAPER));
            tape_strip(b, v2(-10.0, -129.0), 84.0, 0.08, fade(rgb(TAPE), 0.85));
        });
        pen.text("LOST", v2(0.0, -91.0), display(50.0, ink));
        pen.text("GRAVITY", v2(0.0, 66.0), display(35.0, ink));
        pen.text("If found: keep it.", v2(0.0, 98.0), body(21.0, ink));
    });
    pen.cached(&"doodles", V2::ZERO, |b| {
        doodle(b, v2(1822.0, 330.0), 52.0, 3.0, rgb(YELLOW), 4);
        doodle(b, v2(1822.0, 850.0), 50.0, 4.0, rgb(PINK), 6);
    });
    pen.at(v2(108.0, 760.0), -0.25, V2::ONE, |pen| {
        let style = Text { face: Face::Wall, ..display(74.0, rgb(BLUE)) };
        pen.text("wobble", V2::ZERO, style);
    });
}

/// The name of the game, centred on the origin: a throw-up with its overspray, on a buffed patch.
pub fn logo(pen: &mut Pen, size: f32) {
    let k = size / 225.0;
    pen.at(V2::ZERO, 0.0, v2(k, k), |pen| pen.cached(&"logo patch", V2::ZERO, patch));
    let (left, right) = ("TUMBLE", "FIRE");
    let style = Text { face: Face::Logo, ..display(size * 0.98, Color::WHITE) };
    let (a, z) = (pen.width(left, style), pen.width(right, style));
    let from = -(a + z) / 2.0;
    pen.at(V2::ZERO, -0.028, V2::ONE, |pen| {
        for (word, x, color, low) in [
            (left, from + a / 2.0, YELLOW, 0xe86a10),
            (right, from + a + z / 2.0, 0xff3d7f, 0xb01048),
        ] {
            for (d, c, outline) in [
                (v2(9.0, 13.0), 0x0c0b0c, 13.0),
                (V2::ZERO, PAPER_WHITE, 11.0),
                (V2::ZERO, INK, 5.0),
                (v2(0.0, 5.0), low, 0.0),
                (V2::ZERO, color, 0.0),
            ] {
                let style = Text { color: rgb(c), ..style }.outline(outline * k);
                pen.text(word, v2(x, 0.0) + d * k, style.outline_color(rgb(c)));
            }
        }
    });
}

fn patch(b: &mut Brush) {
    for i in 0..5u32 {
        let y = -96.0 + 46.0 * i as f32;
        let (l, r) = (760.0 + 70.0 * hash(i), 740.0 + 90.0 * hash(i + 9));
        b.line(v2(-l, y + 8.0), v2(r, y - 6.0), 58.0, rgb(0x2e2c30));
    }
    for i in 0..220u32 {
        let at = v2((hash(i * 3) - 0.5) * 1560.0, (hash(i * 5 + 1) - 0.5) * 290.0);
        let c = if at.x < 160.0 { YELLOW } else { PINK };
        b.circle(at, 1.0 + 3.5 * hash(i * 7).powi(3), fade(rgb(c), 0.7));
    }
}
