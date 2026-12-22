//! What is behind the arena, per theme: a distant and a near scene that never change, with
//! something moving in between.
//!
//! Coordinates are screen pixels from the middle of the screen, drawn a little beyond its edges so
//! that parallax and shake never show a border.

use super::brush::*;
use super::theme::Palette;
use godot::builtin::{Color, Vector2};
use std::f32::consts::{PI, TAU};
use tumblefire_core::protocol::Theme;

const W: f32 = 1040.0;
const H: f32 = 620.0;

pub fn paint_far(b: &mut Brush, theme: Theme, p: &Palette) {
    let [top, middle, bottom] = p.sky;
    let bend = 60.0;
    b.gradient_quad([v2(-W, -H), v2(W, -H), v2(W, bend), v2(-W, bend)], [top, top, middle, middle]);
    b.gradient_quad(
        [v2(-W, bend), v2(W, bend), v2(W, H), v2(-W, H)],
        [middle, middle, bottom, bottom],
    );
    match theme {
        Theme::Dusk => {
            stars(b, 70, -60.0);
            sun(b, v2(-420.0, 170.0), 210.0, rgb(0xe8837a), rgb(0xf6b98a));
            ridge(b, p.far, p.sky[2], |x| 210.0 + hills(x, 0.0042, 60.0, 1.0));
        }
        Theme::Foundry => {
            b.glow(v2(300.0, 560.0), 900.0, fade(p.accent, 0.35));
            for i in 0..11 {
                let x = -980.0 + i as f32 * 190.0 + hash(i) * 80.0;
                let (w, y) = (34.0 + hash(i + 40) * 46.0, 40.0 + hash(i + 80) * 220.0);
                b.poly(&rect_points(v2(x, y + 400.0), v2(w, 400.0)), p.far);
                b.poly(&rect_points(v2(x, y), v2(w + 9.0, 14.0)), lighter(p.far, 0.08));
                for k in 0..4 {
                    let lit = if hash(i * 7 + k) > 0.45 { 0.75 } else { 0.12 };
                    let at = v2(x, y + 60.0 + k as f32 * 54.0);
                    b.poly(&rect_points(at, v2(9.0, 13.0)), fade(p.accent, lit));
                }
            }
        }
        Theme::Glacier => {
            stars(b, 90, 0.0);
            sun(b, v2(520.0, -260.0), 70.0, rgb(0xcfeaf2), rgb(0xf2fcff));
            for i in 0..8 {
                let x = -980.0 + i as f32 * 280.0;
                peak(b, v2(x, 40.0 + hash(i + 3) * 150.0), 250.0 + hash(i) * 120.0, p.far);
            }
        }
        Theme::Meadow => {
            sun(b, v2(480.0, -250.0), 105.0, rgb(0xf2e2a0), rgb(0xfff6cf));
            ridge(b, p.far, lighter(p.far, 0.12), |x| 150.0 + hills(x, 0.0035, 80.0, 4.0));
        }
        Theme::Neon => {
            stars(b, 80, 0.0);
            striped_sun(b, v2(0.0, 60.0), 290.0, rgb(0xff5fa2), rgb(0xffc25e));
            skyline(b, p.far, 40.0, 130.0, 21, None);
        }
        Theme::Desert => {
            sun(b, v2(-300.0, -40.0), 170.0, rgb(0xf2b36b), rgb(0xffe2a0));
            for i in 0..6 {
                let x = -950.0 + i as f32 * 390.0 + hash(i + 9) * 120.0;
                mesa(b, v2(x, 130.0 + hash(i) * 90.0), 100.0 + hash(i + 5) * 110.0, p.far);
            }
            ridge(b, p.far, lighter(p.far, 0.1), |x| 330.0 + hills(x, 0.004, 26.0, 2.0));
        }
    }
}

pub fn paint_near(b: &mut Brush, theme: Theme, p: &Palette) {
    match theme {
        Theme::Dusk => {
            ridge(b, p.mid, darker(p.mid, 0.1), |x| 320.0 + hills(x, 0.0055, 60.0, 7.0));
            pines(b, p.mid, 26, |x| 330.0 + hills(x, 0.0055, 60.0, 7.0), 60.0);
            ridge(b, p.near, darker(p.near, 0.2), |x| 440.0 + hills(x, 0.004, 50.0, 3.0));
            pines(b, p.near, 17, |x| 452.0 + hills(x, 0.004, 50.0, 3.0), 95.0);
        }
        Theme::Foundry => {
            // girders with rivets, and a lattice
            for (y, h, c) in [(-500.0, 26.0, p.near), (430.0, 20.0, p.mid)] {
                b.poly(&rect_points(v2(0.0, y), v2(W, h)), c);
                b.poly(&rect_points(v2(0.0, y - h + 5.0), v2(W, 5.0)), lighter(c, 0.07));
                for i in 0..34 {
                    b.circle(v2(-1010.0 + i as f32 * 62.0, y + 6.0), 5.0, lighter(c, 0.12));
                }
            }
            for i in 0..18 {
                let x = -1020.0 + i as f32 * 120.0;
                b.line(v2(x, 450.0), v2(x + 60.0, 560.0), 13.0, p.mid);
                b.line(v2(x + 60.0, 560.0), v2(x + 120.0, 450.0), 13.0, p.mid);
            }
            for i in 0..5 {
                let x = -820.0 + i as f32 * 410.0 + hash(i) * 120.0;
                let len = 60.0 + hash(i + 20) * 170.0;
                b.line(v2(x, -480.0), v2(x, -480.0 + len), 6.0, p.near);
                b.arc(v2(x, -480.0 + len + 16.0), 16.0, 8.0, -0.5 * PI, 0.8 * PI, p.near);
            }
        }
        Theme::Glacier => {
            for i in 0..7 {
                let x = -900.0 + i as f32 * 310.0;
                peak(b, v2(x, 210.0 + hash(i + 13) * 110.0), 220.0 + hash(i + 2) * 90.0, p.mid);
            }
            ridge(b, p.near, darker(p.near, 0.2), |x| 440.0 + hills(x, 0.004, 40.0, 5.0));
        }
        Theme::Meadow => {
            let line = |x| 290.0 + hills(x, 0.0045, 70.0, 9.0);
            ridge(b, p.mid, lighter(p.mid, 0.06), line);
            trees(b, p.mid, 15, line, 46.0);
            let line = |x| 430.0 + hills(x, 0.0038, 55.0, 2.0);
            ridge(b, p.near, darker(p.near, 0.15), line);
            trees(b, p.near, 10, line, 74.0);
        }
        Theme::Neon => skyline(b, p.mid, 250.0, 190.0, 17, Some(p)),
        Theme::Desert => {
            ridge(b, p.mid, darker(p.mid, 0.08), |x| 390.0 + hills(x, 0.0036, 60.0, 8.0));
            ridge(b, p.near, darker(p.near, 0.15), |x| 480.0 + hills(x, 0.005, 40.0, 1.0));
            for i in 0..9 {
                let x = -960.0 + i as f32 * 230.0 + hash(i + 31) * 110.0;
                let y = 490.0 + hills(x, 0.005, 40.0, 1.0);
                cactus(b, v2(x, y), 50.0 + hash(i + 4) * 60.0, p.near);
            }
        }
    }
    vignette(b);
}

/// Between the two; `t` in seconds.
pub fn paint_moving(b: &mut Brush, theme: Theme, p: &Palette, t: f32) {
    match theme {
        Theme::Dusk => {
            clouds(b, rgb(0xe9a3a0), 0.16, t, 5);
            for i in 0..3 {
                let x = wrap(-500.0 + i as f32 * 640.0 + t * (7.0 + i as f32 * 2.0));
                let y = -260.0 + hash(i + 60) * 190.0 + (t * 0.5 + i as f32).sin() * 12.0;
                let stripes = [rgb(0xc9736f), rgb(0xe0a873)];
                balloon(b, v2(x, y), 34.0 + hash(i) * 18.0, stripes);
            }
        }
        Theme::Foundry => {
            for i in 0..5 {
                let at = v2(-800.0 + i as f32 * 420.0, -90.0 + hash(i + 70) * 330.0);
                let r = 90.0 + hash(i + 8) * 100.0;
                let spin = if i % 2 == 0 { 0.16 } else { -0.22 };
                gear(b, at, r, t * spin, mix(p.far, p.mid, 0.5));
            }
            motes(b, 46, t, v2(12.0, -46.0), |i, blink| {
                (1.6 + hash(i) * 2.6, fade(p.accent, 0.25 + 0.6 * blink))
            });
        }
        Theme::Glacier => {
            aurora(b, t);
            motes(b, 90, t, v2(-16.0, 42.0), |i, _| {
                (1.5 + hash(i) * 3.0, fade(Color::WHITE, 0.25 + 0.4 * hash(i + 9)))
            });
        }
        Theme::Meadow => {
            clouds(b, Color::WHITE, 0.2, t, 6);
            motes(b, 34, t, v2(16.0, 7.0), |i, blink| {
                (2.0 + hash(i) * 2.0, fade(p.accent, 0.2 + 0.45 * blink))
            });
        }
        Theme::Neon => {
            grid_floor(b, fade(p.accent, 0.5), t);
            for i in 0..7 {
                let x = -900.0 + i as f32 * 300.0;
                let y = -330.0 + hash(i + 50) * 260.0 + (t * 0.6 + i as f32 * 2.0).sin() * 16.0;
                let c = fade(if i % 2 == 0 { p.cap } else { p.accent }, 0.3);
                let r = 18.0 + hash(i) * 20.0;
                let n = 3 + i as usize % 3;
                let corner = |k: usize| v2(x, y) + dir(t * 0.25 + k as f32 * TAU / n as f32) * r;
                for k in 0..n {
                    b.line(corner(k), corner(k + 1), 3.0, c);
                }
            }
        }
        Theme::Desert => {
            clouds(b, rgb(0xffd9a0), 0.12, t, 4);
            motes(b, 50, t, v2(70.0, 6.0), |i, _| {
                (1.3 + hash(i) * 2.2, fade(p.cap_light, 0.18 + 0.2 * hash(i + 3)))
            });
        }
    }
}

// ---------------------------------------------------------------- pieces

fn wrap(x: f32) -> f32 {
    (x + W + 100.0).rem_euclid(2.0 * W + 200.0) - W - 100.0
}

fn hills(x: f32, freq: f32, height: f32, seed: f32) -> f32 {
    ((x * freq + seed).sin() + (x * freq * 2.3 + seed * 3.1).sin() * 0.45) * height * 0.7
}

/// Fills everything below a line.
fn ridge(b: &mut Brush, color: Color, bottom: Color, y: impl Fn(f32) -> f32) {
    const STEP: f32 = 40.0;
    let mut x = -W;
    while x < W {
        let (l, r) = (v2(x, y(x)), v2(x + STEP, y(x + STEP)));
        let clear = fade(color, 0.0);
        let up = v2(0.0, -1.5);
        b.gradient_quad([l + up, r + up, r, l], [clear, clear, color, color]);
        b.gradient_quad([l, r, v2(r.x, H), v2(l.x, H)], [color, color, bottom, bottom]);
        x += STEP;
    }
}

fn stars(b: &mut Brush, n: u32, below: f32) {
    for i in 0..n {
        let at = v2(hash(i) * 2.0 * W - W, below - hash(i + 500) * (H + below - 20.0));
        let a = 0.15 + 0.5 * hash(i + 900);
        b.circle(at, 1.2 + 1.6 * hash(i + 300), fade(Color::WHITE, a));
    }
}

fn sun(b: &mut Brush, at: Vector2, r: f32, color: Color, core: Color) {
    b.glow(at, r * 3.4, fade(color, 0.4));
    b.circle(at, r * 1.32, fade(color, 0.22));
    b.circle(at, r * 1.15, fade(color, 0.4));
    b.circle(at, r, mix(color, core, 0.35));
    b.circle(at + v2(-0.06, -0.08) * r, r * 0.84, mix(color, core, 0.65));
}

fn striped_sun(b: &mut Brush, at: Vector2, r: f32, low: Color, high: Color) {
    b.glow(at, r * 2.2, fade(low, 0.3));
    let disc = circle_points(at, r);
    let mut y = -r;
    while y < r {
        // Gaps widen towards the bottom.
        let down = (y / r + 1.0) * 0.5;
        let (band, gap) = (30.0, 1.0 + 15.0 * (down - 0.35).max(0.0));
        let slab = rect_points(at + v2(0.0, y + band / 2.0), v2(r, (band - gap) / 2.0));
        let c = |p: Vector2| fade(mix(high, low, ((p.y - at.y) / r + 1.0) * 0.55), 0.55);
        b.poly_with(&clip(&disc, &slab), c);
        y += band;
    }
}

/// Two-tone mountain with a snow cap.
fn peak(b: &mut Brush, top: Vector2, half: f32, color: Color) {
    let foot = 640.0;
    let slope = (foot - top.y) / half * 0.62;
    let side = |k: f32, y: f32| v2(top.x + k * (y - top.y) / slope, y);
    let shade = |c: Color| move |p: Vector2| mix(c, darker(c, 0.25), (p.y - top.y) / 600.0);
    let light = lighter(color, 0.13);
    b.poly_with(&[top, side(1.0, foot), v2(top.x - 40.0, foot)], shade(darker(color, 0.1)));
    b.poly_with(&[top, v2(top.x - 40.0, foot), side(-1.0, foot)], shade(light));
    let (s, snow) = (top.y + 85.0, rgb(0xd8eef5));
    let mid = v2(top.x - 6.0, s + 26.0);
    b.poly(&[top, mid, side(-0.45, s - 14.0), side(-1.0, s)], fade(snow, 0.75));
    b.poly(&[top, side(1.0, s + 10.0), side(0.4, s - 20.0), mid], fade(snow, 0.45));
}

fn mesa(b: &mut Brush, top: Vector2, half: f32, color: Color) {
    let foot = 620.0;
    let right = [
        top + v2(-half * 0.1, 0.0),
        top + v2(half, 0.0),
        v2(top.x + half * 1.35, foot),
        v2(top.x + half * 0.1, foot),
    ];
    let whole = [top - v2(half, 0.0), right[1], right[2], v2(top.x - half * 1.4, foot)];
    b.poly(&whole, lighter(color, 0.08));
    b.poly(&right, darker(color, 0.06));
    for i in 0..3 {
        let y = top.y + 26.0 + i as f32 * 44.0;
        let k = half * (1.0 + 0.35 * (y - top.y) / (foot - top.y));
        b.line(v2(top.x - k, y), v2(top.x + k, y), 7.0, fade(lighter(color, 0.2), 0.5));
    }
}

fn cactus(b: &mut Brush, foot: Vector2, h: f32, color: Color) {
    let w = h * 0.24;
    let up = |x: f32, y: f32| foot + v2(x * h, -y * h);
    b.line(up(0.0, -0.2), up(0.0, 1.0), w, color);
    for (side, y) in [(-1.0, 0.45), (1.0, 0.6)] {
        b.line(up(0.0, y), up(side * 0.33, y), w * 0.7, color);
        b.line(up(side * 0.33, y), up(side * 0.33, y + 0.3), w * 0.7, color);
    }
}

fn pines(b: &mut Brush, color: Color, n: u32, y: impl Fn(f32) -> f32, size: f32) {
    for i in 0..n {
        let x = -W + (i as f32 + hash(i + n) * 0.8) * 2.0 * W / n as f32;
        let h = size * (0.6 + 0.7 * hash(i + n * 3));
        for k in 0..3 {
            let (base, w) = (y(x) - h * 0.32 * k as f32 + 8.0, h * (0.34 - 0.08 * k as f32));
            b.poly(&[v2(x - w, base), v2(x, base - h * 0.55), v2(x + w, base)], color);
        }
    }
}

fn trees(b: &mut Brush, color: Color, n: u32, y: impl Fn(f32) -> f32, size: f32) {
    for i in 0..n {
        let x = -W + (i as f32 + hash(i + n) * 0.9) * 2.0 * W / n as f32;
        let r = size * (0.6 + 0.6 * hash(i + n * 5));
        let at = v2(x, y(x) - r * 1.15);
        b.line(at, v2(x, y(x) + 10.0), r * 0.26, darker(color, 0.12));
        b.circle(at + v2(0.45, 0.25) * r, r * 0.66, darker(color, 0.05));
        b.circle(at + v2(-0.45, 0.22) * r, r * 0.62, color);
        b.circle(at, r * 0.8, lighter(color, 0.05));
        b.circle(at + v2(-0.2, -0.25) * r, r * 0.42, lighter(color, 0.11));
    }
}

fn skyline(b: &mut Brush, color: Color, y: f32, height: f32, n: u32, lit: Option<&Palette>) {
    for i in 0..n {
        let x = -W + (i as f32 + 0.5) * 2.0 * W / n as f32;
        let w = (W / n as f32) * (0.75 + 0.45 * hash(i + n));
        let top = y - hash(i * 3 + n) * height;
        let c = |p: Vector2| mix(lighter(color, 0.06), darker(color, 0.35), (p.y - top) / 500.0);
        b.poly_with(&rect_points(v2(x, (top + H) / 2.0), v2(w, (H - top) / 2.0)), c);
        if hash(i + 77) > 0.6 {
            b.line(v2(x, top), v2(x, top - 40.0), 4.0, color);
        }
        let Some(p) = lit else { continue };
        b.line(v2(x - w, top), v2(x + w, top), 3.0, fade(p.accent, 0.4));
        let columns = (w / 15.0) as u32;
        for k in 0..columns * 9 {
            if hash(i * 131 + k) > 0.68 {
                let (cx, cy) = (k % columns, k / columns);
                let at = v2(
                    x - w + (cx as f32 + 0.5) * 2.0 * w / columns as f32,
                    top + 28.0 + cy as f32 * 27.0,
                );
                let hue = if hash(k + i) > 0.5 { p.cap } else { p.accent };
                b.poly(&rect_points(at, v2(5.0, 7.0)), fade(hue, 0.16 + 0.2 * hash(k * 3)));
            }
        }
    }
}

fn clouds(b: &mut Brush, color: Color, alpha: f32, t: f32, n: u32) {
    for i in 0..n {
        let depth = 0.6 + 0.6 * hash(i + 11);
        let x = wrap(i as f32 * 2.0 * W / n as f32 - W + t * 9.0 * depth);
        let y = -430.0 + 330.0 * hash(i + 21);
        let s = 58.0 * depth;
        let c = fade(color, alpha);
        // Three stacked bars rather than overlapping circles, so translucency stays even.
        for (dx, dy, len) in [(0.0, 0.0, 2.6), (0.35, -0.62, 1.5), (-0.25, 0.6, 1.7)] {
            let mid = v2(x + dx * s, y + dy * s);
            b.line(mid - v2(len * s * 0.5, 0.0), mid + v2(len * s * 0.5, 0.0), s * 0.6, c);
        }
    }
}

fn balloon(b: &mut Brush, at: Vector2, r: f32, stripes: [Color; 2]) {
    let dark = darker(stripes[0], 0.45);
    let basket = at + v2(0.0, r * 1.75);
    b.line(at + v2(-0.6, 0.7) * r, basket, 2.0, dark);
    b.line(at + v2(0.6, 0.7) * r, basket, 2.0, dark);
    b.poly(&rounded(&rect_points(basket, v2(r * 0.24, r * 0.19)), 4.0), dark);
    let xf = Xf::at(at);
    for (w, c) in [(1.0, stripes[0]), (0.66, stripes[1]), (0.3, stripes[0])] {
        b.oval(&xf, v2(0.0, 0.0), v2(w * r, r), c);
        let skirt =
            [v2(-w * 0.75, 0.62), v2(w * 0.75, 0.62), v2(w * 0.25, 1.25), v2(-w * 0.25, 1.25)];
        b.poly(&skirt.map(|p| at + p * r), c);
    }
}

fn gear(b: &mut Brush, at: Vector2, r: f32, rot: f32, color: Color) {
    let teeth = (r / 11.0) as usize;
    let pts: Vec<_> = (0..teeth * 4)
        .map(|i| {
            let reach = if i % 4 < 2 { r } else { r * 0.84 };
            at + dir(rot + (i as f32 - 0.5) * TAU / (teeth * 4) as f32) * reach
        })
        .collect();
    b.star(at, &pts, color, color);
    b.ring(at, r * 0.6, r * 0.12, darker(color, 0.25));
    for i in 0..5 {
        b.circle(at + dir(rot + i as f32 * TAU / 5.0) * r * 0.38, r * 0.09, darker(color, 0.25));
    }
    b.circle(at, r * 0.16, lighter(color, 0.1));
}

fn aurora(b: &mut Brush, t: f32) {
    let hues = [rgb(0x6ff2c4), rgb(0x73c8ff), rgb(0xb59bff)];
    for (i, hue) in hues.into_iter().enumerate() {
        let k = i as f32;
        let y = |x: f32| {
            -330.0
                + k * 62.0
                + (x * 0.003 + t * 0.14 + k * 2.0).sin() * 58.0
                + (x * 0.0071 - t * 0.1 + k).sin() * 24.0
        };
        const STEP: f32 = 52.0;
        let mut x = -W;
        while x < W {
            let glow = |x: f32| {
                let a = 0.5 + 0.5 * (x * 0.006 + t * 0.35 + k * 4.0).sin();
                fade(hue, 0.07 + 0.24 * a)
            };
            let (l, r) = (y(x), y(x + STEP));
            let (cl, cr) = (glow(x), glow(x + STEP));
            let (h, clear) = (170.0, fade(hue, 0.0));
            b.gradient_quad(
                [v2(x, l - h), v2(x + STEP, r - h), v2(x + STEP, r), v2(x, l)],
                [clear, clear, cr, cl],
            );
            b.gradient_quad(
                [v2(x, l), v2(x + STEP, r), v2(x + STEP, r + 26.0), v2(x, l + 26.0)],
                [cl, cr, clear, clear],
            );
            x += STEP;
        }
    }
}

/// Specks drifting with `flow`; `look` gives radius and colour from an index and a 0..1 twinkle.
fn motes(b: &mut Brush, n: u32, t: f32, flow: Vector2, look: impl Fn(u32, f32) -> (f32, Color)) {
    for i in 0..n {
        let depth = 0.5 + hash(i + 200);
        let sway = (t * (0.6 + hash(i + 700)) + i as f32).sin() * 14.0;
        let x = wrap(hash(i + 100) * 2.0 * W + (flow.x * t) * depth + sway);
        let y = (hash(i + 400) * 2.0 * H + flow.y * t * depth).rem_euclid(2.0 * H) - H;
        let (r, c) = look(i, 0.5 + 0.5 * (t * 2.0 * depth + i as f32 * 1.7).sin());
        b.circle(v2(x, y), r * depth, c);
    }
}

fn grid_floor(b: &mut Brush, color: Color, t: f32) {
    let horizon = 190.0;
    for i in -14..=14 {
        let x = i as f32;
        let near = v2(x * 210.0, H);
        b.line(v2(x * 62.0, horizon), near, 2.0, fade(color, 0.55));
    }
    for i in 0..12 {
        let z = (i as f32 + (t * 0.35).fract()) / 12.0;
        let y = horizon + (H - horizon) * z * z;
        b.line(v2(-W, y), v2(W, y), 1.5 + 2.0 * z, fade(color, 0.15 + 0.6 * z));
    }
}

fn vignette(b: &mut Brush) {
    let (dark, clear) =
        (Color::from_rgba(0.0, 0.0, 0.02, 0.36), Color::from_rgba(0.0, 0.0, 0.02, 0.0));
    let (w, h) = (300.0, 210.0);
    for s in [-1.0, 1.0] {
        b.gradient_quad(
            [v2(s * W, -H), v2(s * W, H), v2(s * (W - w), H), v2(s * (W - w), -H)],
            [dark, dark, clear, clear],
        );
        b.gradient_quad(
            [v2(-W, s * H), v2(W, s * H), v2(W, s * (H - h)), v2(-W, s * (H - h))],
            [dark, dark, clear, clear],
        );
    }
}
