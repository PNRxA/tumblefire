//! The pictures that stand for the game outside of it: its icon and the splash of the engine.
//! `--proof=brand` shows them, and `--brand=<directory>` saves them, for `tools/brand/pack.py` to
//! turn into the files that exports need.

use super::blob::{Pose, blob};
use super::kit::*;
use super::{Ctx, wall};
use crate::arena::brush::{Brush, clip, dir, rounded};
use crate::style::colors::{PINK, TAPE, YELLOW_LOW};
use crate::style::ink::{corners, dots, gnawed, overspray};
use crate::style::paper::tape_strip;
use godot::classes::control::MouseFilter;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{Control, SubViewport, TextureRect};
use godot::prelude::*;
use std::f32::consts::TAU;
use tumblefire_core::protocol::PlayerLook;

/// Name, size, and what is painted around the middle of it.
type Picture = (&'static str, V2, fn(&mut Pen));

const PICTURES: [Picture; 4] = [
    ("icon", v2(1024.0, 1024.0), icon),
    ("icon_small", v2(1024.0, 1024.0), icon_small),
    ("icon_tiny", v2(1024.0, 1024.0), icon_tiny),
    ("splash", v2(1280.0, 720.0), splash),
];

/// The one on the poster: it found a hat.
const MASCOT: PlayerLook =
    PlayerLook { color: 2, face: 5, hat: 20, pattern: 0, trail: 0, pop: 0, pose: 0 };

fn poster(pen: &mut Pen, half: f32, seed: u32) {
    pen.cached(&("icon poster", half as i32), V2::ZERO, |b| {
        let r = rect(-half, -half, half * 2.0, half * 2.0);
        let torn = |r: Rect2, depth: f32| gnawed(&corners(r), depth, 46.0, seed);
        let ink = rgb(INK);
        b.star(v2(0.0, 0.0), &torn(r, 26.0), ink, ink);
        b.star(v2(0.0, 0.0), &torn(r.grow(-20.0), 20.0), rgb(PAPER), rgb(PAPER));
        let pic = r.grow(-52.0);
        b.star(v2(0.0, 0.0), &torn(pic, 16.0), rgb(PINK), rgb(PINK));
        // Rays from behind the hero, and the dots of a cheap printer.
        for i in 0..14 {
            let a = (i as f32 + 0.25) * TAU / 14.0;
            let ray = [V2::ZERO, dir(a - 0.11) * 2000.0, dir(a + 0.11) * 2000.0];
            let ray = clip(&ray, &corners(pic.grow(-9.0)));
            b.poly(&ray, rgb(0xff6a9f));
        }
        dots(b, pic.grow(-14.0), 46.0, rgb(0xb01048), |x, y| {
            (x * 0.45 + y * 0.8 - 0.55).max(0.0) * 1.1
        });
    });
}

fn icon(pen: &mut Pen) {
    poster(pen, 470.0, 5);
    pen.cached(&"icon cloud", V2::ZERO, |b| {
        overspray(b, v2(0.0, 60.0), 300.0, rgb(YELLOW), 4);
        for (x, turn) in [(-390.0, -0.7), (390.0, 0.68)] {
            tape_strip(b, v2(x, -404.0), 250.0, turn, rgb(TAPE));
        }
    });
    let pose = Pose { look: v2(0.4, 0.0), tilt: -0.07, ..Default::default() };
    blob(pen, v2(0.0, 84.0), 246.0, MASCOT, pose);
}

/// For sizes at which there is no room for a poster.
fn icon_small(pen: &mut Pen) {
    plate(pen);
    let pose = Pose { look: v2(0.2, 0.0), ..Default::default() };
    blob(pen, v2(0.0, 118.0), 306.0, MASCOT, pose);
}

/// For those at which there is no room for a hat either.
fn icon_tiny(pen: &mut Pen) {
    plate(pen);
    let pose = Pose { look: V2::ZERO, ..Default::default() };
    blob(pen, v2(0.0, 0.0), 390.0, PlayerLook { hat: 0, ..MASCOT }, pose);
}

fn plate(pen: &mut Pen) {
    pen.cached(&"icon plate", V2::ZERO, |b| {
        let r = rect(-500.0, -500.0, 1000.0, 1000.0);
        b.poly(&rounded(&corners(r), 70.0), rgb(INK));
        b.poly(&rounded(&corners(r.grow(-44.0)), 40.0), rgb(PINK));
    });
}

fn splash(pen: &mut Pen) {
    pen.at(v2(0.0, 30.0), 0.0, V2::ONE, |pen| wall::logo(pen, 170.0));
    pen.cached(&"splash tape", v2(0.0, 214.0), |b: &mut Brush| {
        let bar = rect(-300.0, -9.0, 600.0, 18.0);
        b.poly(&corners(bar), rgb(YELLOW_LOW));
        crate::style::ink::stripes(b, &corners(bar), 18.0, rgb(INK));
    });
    let look = |color, face, hat| PlayerLook { color, face, hat, ..MASCOT };
    for (x, y, r, l, tilt) in [
        (-330.0, -118.0, 62.0, look(3, 0, 25), -0.1),
        (0.0, -140.0, 78.0, MASCOT, 0.05),
        (326.0, -120.0, 64.0, look(4, 4, 8), 0.12),
    ] {
        let pose = Pose { look: v2(-x / 700.0, 0.3), tilt, ..Default::default() };
        blob(pen, v2(x, y), r, l, pose);
    }
}

/// `save_to`: where to put the pictures, if they are wanted as files.
pub fn build(ctx: &Ctx, root: &Gd<Control>, save_to: Option<String>) {
    sketch(ctx, root, rect(0.0, 0.0, W, H), |pen| {
        pen.fill(rect(0.0, 0.0, W, H), rgb(0x6d6a66));
        pen.fill(rect(0.0, 760.0, W, 320.0), rgb(0xe9e6df));
    });
    let mut stages = vec![];
    for (i, (name, size, paint)) in PICTURES.into_iter().enumerate() {
        // The splash is made twice as large as it is needed, and icons are as large as they get.
        let k = if name == "splash" { 2.0 } else { 1.0 };
        let mut stage = SubViewport::new_alloc();
        stage.set_size(Vector2i::new((size.x * k) as i32, (size.y * k) as i32));
        stage.set_disable_3d(true);
        stage.set_transparent_background(true);
        stage.set_update_mode(UpdateMode::ALWAYS);
        let mut canvas = Control::new_alloc();
        canvas.set_size(size * k);
        stage.add_child(&canvas);
        drawn(ctx, &canvas, move |pen| pen.at(size * k / 2.0, 0.0, v2(k, k), paint));
        root.clone().add_child(&stage);
        let texture = stage.get_texture().expect("a viewport has one");
        let shown: &[(f32, f32, f32)] = match i {
            0 => &[
                (20.0, 20.0, 700.0),
                (40.0, 800.0, 128.0),
                (190.0, 800.0, 96.0),
                (310.0, 800.0, 64.0),
            ],
            1 => &[(1560.0, 60.0, 320.0), (420.0, 800.0, 48.0), (500.0, 800.0, 32.0)],
            2 => &[(1560.0, 400.0, 320.0), (560.0, 800.0, 24.0), (610.0, 800.0, 16.0)],
            _ => &[(740.0, 20.0, 800.0), (1000.0, 780.0, 480.0)],
        };
        for &(x, y, w) in shown {
            let mut view = TextureRect::new_alloc();
            view.set_texture(&texture);
            view.set_mouse_filter(MouseFilter::IGNORE);
            view.set_expand_mode(godot::classes::texture_rect::ExpandMode::IGNORE_SIZE);
            place(root, &view, rect(x, y, w, w * size.y / size.x));
        }
        stages.push((name, texture));
    }
    let Some(folder) = save_to else { return };
    let mut frames = 0;
    sketch(ctx, root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        frames += 1;
        // Give them time to appear.
        if frames != 20 {
            return;
        }
        for (name, texture) in &stages {
            let path = format!("{folder}/{name}.png");
            let done = texture.get_image().map(|i| i.save_png(&path));
            godot_print!("{path}: {done:?}");
        }
    });
}
