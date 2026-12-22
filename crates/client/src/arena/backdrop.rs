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
        Theme::Lagoon => {
            stars(b, 50, -200.0);
            sun(b, v2(330.0, 150.0), 120.0, rgb(0xff9a6b), rgb(0xffe0a3));
            // The sea, with the sun in it.
            let horizon = 190.0;
            let (light, deep) = (rgb(0xc98a72), darker(p.mid, 0.1));
            b.gradient_quad(
                [v2(-W, horizon), v2(W, horizon), v2(W, H), v2(-W, H)],
                [light, light, deep, deep],
            );
            for i in 0..16 {
                let y = horizon + 6.0 + (i * i) as f32 * 1.7;
                let w = 118.0 * (0.4 + 0.7 * hash(i + 3)) * (1.0 - i as f32 * 0.03);
                let at = v2(330.0 + (hash(i + 9) - 0.5) * 50.0, y);
                b.line(at - v2(w, 0.0), at + v2(w, 0.0), 5.0, fade(rgb(0xffe0a3), 0.5));
            }
            for (x, w, h) in [(-640.0, 300.0, 120.0), (-180.0, 130.0, 46.0), (850.0, 210.0, 90.0)] {
                let hump: Vec<_> = (0..=20)
                    .map(|i| {
                        let k = i as f32 / 10.0 - 1.0;
                        v2(
                            x + k * w,
                            horizon + 4.0 - h * (1.0 - k * k) * (1.0 + 0.2 * (k * 5.0).sin()),
                        )
                    })
                    .collect();
                b.poly_with(&hump, |q| mix(p.far, light, ((q.y - 100.0) / 260.0).clamp(0.0, 0.5)));
            }
        }
        Theme::Orbit => {
            b.glow(v2(-350.0, -150.0), 760.0, fade(rgb(0x7a4ad6), 0.28));
            b.glow(v2(560.0, 340.0), 820.0, fade(rgb(0x2f7bd0), 0.24));
            stars(b, 190, 600.0);
            // The planet, half in the dark.
            let (at, r) = (v2(430.0, 130.0), 260.0);
            let xf = Xf::new(at, -0.32);
            let ring = |b: &mut Brush, from: f32, to: f32| {
                for (k, w, c) in [(1.55, 26.0, 0xd9b98a), (1.78, 12.0, 0xb58f7a)] {
                    let pts: Vec<_> = (0..=30)
                        .map(|i| from + (to - from) * i as f32 / 30.0)
                        .map(|a| xf.p(v2(a.cos() * r * k, a.sin() * r * k * 0.24)))
                        .collect();
                    b.stroke(&pts, w, fade(rgb(c), 0.75), false);
                }
            };
            ring(b, PI, TAU);
            b.glow(at, r * 1.7, fade(rgb(0x74c7ff), 0.3));
            let disc = circle_points(at, r);
            b.poly(&disc, rgb(0x3f78b8));
            for (y, h, c) in [(-0.62, 0.13, 0x6fb0d8), (-0.2, 0.2, 0x5595cb), (0.32, 0.1, 0x86c3dd)]
            {
                let band = xf.all(&rect_points(v2(0.0, y * r), v2(r * 1.2, h * r)));
                b.poly(&clip(&disc, &band), rgb(c));
            }
            b.poly_with(&disc, |q| {
                let k = ((q - at).dot(v2(0.8, 0.6)) / r * 0.7 + 0.35).clamp(0.0, 0.85);
                fade(rgb(0x070818), k)
            });
            ring(b, 0.0, PI);
        }
        Theme::Cloudtop => {
            sun(b, v2(-520.0, -270.0), 95.0, rgb(0xffe9a0), rgb(0xfffbe0));
            puffs(b, p.far, 330.0, 120.0, 13, 3);
            puffs(b, p.mid, 430.0, 105.0, 15, 40);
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
        Theme::Lagoon => {
            // Beaches in the corners, with palms leaning over the water.
            for (s, k) in [(-1.0, 0), (1.0, 1)] {
                let line =
                    |x: f32| 390.0 + (1.0 - (x / 520.0).min(1.0)).powi(2) * -150.0 + x * 0.28;
                let mut shore = vec![v2(s * W, H)];
                shore.extend((0..=16).map(|i| {
                    let x = i as f32 * 42.0;
                    v2(s * (W - x), line(x).min(H))
                }));
                b.poly(&shore, p.near);
                for i in 0..4 {
                    let x = 60.0 + 150.0 * i as f32 + 60.0 * hash(i + k * 9);
                    let foot = v2(s * (W - x), line(x) + 12.0);
                    palm(b, foot, 250.0 - 34.0 * i as f32 + 50.0 * hash(i + k), -s, p.near);
                }
            }
        }
        Theme::Orbit => {
            // The station: trusses above and below, a dish and lit windows.
            for (y, h, c) in [(-470.0, 42.0, p.near), (500.0, 60.0, p.mid)] {
                for e in [-h, h] {
                    b.line(v2(-W, y + e), v2(W, y + e), 11.0, c);
                }
                for i in 0..24 {
                    let x = -W + i as f32 * 90.0;
                    b.line(v2(x, y - h), v2(x + 45.0, y + h), 7.0, c);
                    b.line(v2(x + 45.0, y + h), v2(x + 90.0, y - h), 7.0, c);
                }
            }
            for (x, w, h) in [(-820.0, 170.0, 200.0), (760.0, 120.0, 150.0)] {
                let hull = rounded(&rect_points(v2(x, 560.0), v2(w, h)), 46.0);
                b.poly(&hull, p.near);
                b.poly(
                    &rounded(&rect_points(v2(x, 560.0 - h + 16.0), v2(w - 44.0, 5.0)), 5.0),
                    lighter(p.near, 0.14),
                );
                for i in 0..(w / 26.0) as u32 {
                    let at = v2(x - w + 40.0 + i as f32 * 48.0, 560.0 - h * 0.62);
                    if at.x < x + w - 20.0 && hash(i + w as u32) > 0.25 {
                        b.circle(at, 11.0, darker(p.near, 0.4));
                        b.circle(at, 8.0, fade(rgb(0xffd98a), 0.75));
                    }
                }
            }
            let dish = v2(-820.0, 320.0);
            b.line(dish, v2(-820.0, 380.0), 12.0, p.near);
            b.arc(dish - v2(-20.0, 42.0), 62.0, 13.0, 0.5, 2.5, p.near);
            b.line(dish - v2(-10.0, 0.0), dish + v2(34.0, -62.0), 5.0, p.near);
        }
        Theme::Cloudtop => {
            puffs(b, p.near, 520.0, 120.0, 12, 80);
            puffs(b, lighter(p.near, 0.4), 590.0, 90.0, 15, 120);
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
        Theme::Lagoon => {
            clouds(b, rgb(0xffb48f), 0.2, t, 5);
            // Glitter on the water.
            for i in 0..60 {
                let y = 200.0 + 330.0 * hash(i + 14).powi(2);
                let near = (y - 190.0) / 330.0;
                let x = wrap(hash(i + 31) * 2.0 * W + t * (3.0 + 9.0 * near));
                let a = (t * (0.8 + hash(i)) + i as f32).sin().max(0.0) * 0.45;
                let w = 6.0 + 26.0 * near;
                b.line(v2(x - w, y), v2(x + w, y), 1.5 + 2.5 * near, fade(rgb(0xffe6b8), a));
            }
            // A sail going by, and gulls.
            let at = v2(wrap(-300.0 + t * 11.0), 214.0 + (t * 0.9).sin() * 2.0);
            let hull = [v2(-34.0, 0.0), v2(38.0, 0.0), v2(24.0, 13.0), v2(-24.0, 13.0)];
            b.poly(&hull.map(|q| q + at), rgb(0x5a3040));
            b.poly(
                &[v2(-2.0, -4.0), v2(-2.0, -74.0), v2(32.0, -4.0)].map(|q| q + at),
                rgb(0xffeed8),
            );
            b.poly(
                &[v2(-7.0, -4.0), v2(-7.0, -60.0), v2(-28.0, -4.0)].map(|q| q + at),
                rgb(0xf0a07a),
            );
            birds(b, t, fade(rgb(0xfff0dc), 0.8), 5);
        }
        Theme::Orbit => {
            for i in 0..9 {
                // tumbling rocks
                let depth = 0.4 + 0.6 * hash(i + 2);
                let x = wrap(hash(i + 60) * 2.0 * W - t * 14.0 * depth);
                let y = -380.0 + 640.0 * hash(i + 70) + (t * 0.3 + i as f32).sin() * 10.0;
                let (r, turn) = (34.0 * depth, t * (hash(i + 5) - 0.5) + i as f32);
                let rock: Vec<_> = (0..9)
                    .map(|k| {
                        let reach = r * (0.75 + 0.35 * hash(i * 9 + k));
                        v2(x, y) + dir(turn + k as f32 * TAU / 9.0) * reach
                    })
                    .collect();
                b.poly(&rock, p.far);
                b.poly(&clip_half(&rock, v2(x, y), v2(0.6, 0.8)), darker(p.far, 0.3));
                b.circle(v2(x, y) + dir(turn) * r * 0.35, r * 0.16, darker(p.far, 0.4));
            }
            // Something falls past now and then.
            let run = (t * 0.13).fract() * 6.0;
            if run < 1.0 {
                let lap = (t * 0.13) as u32;
                let from = v2(-900.0 + 1200.0 * hash(lap), -560.0 + 200.0 * hash(lap + 9));
                let at = from + v2(900.0, 420.0) * run;
                let a = (run * (1.0 - run) * 4.0).min(1.0);
                b.taper(at - v2(170.0, 79.0), at, 0.5, 5.0, fade(Color::WHITE, 0.8 * a));
            }
        }
        Theme::Cloudtop => {
            clouds(b, Color::WHITE, 0.4, t, 7);
            for i in 0..3 {
                let x = wrap(-700.0 + i as f32 * 760.0 + t * (8.0 + i as f32 * 3.0));
                let y = -190.0 + hash(i + 30) * 260.0 + (t * 0.6 + i as f32 * 2.0).sin() * 14.0;
                let pairs = [[0xe8695f, 0xffe3b0], [0x5a7fd6, 0xe9f2ff], [0xf0b04a, 0xfff1c4]];
                let stripes = pairs[i as usize % 3].map(rgb);
                balloon(b, v2(x, y), 42.0 + hash(i) * 22.0, stripes);
            }
            birds(b, t, fade(rgb(0x2b4a78), 0.7), 6);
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

/// A bank of cumulus: everything below a row of circles.
fn puffs(b: &mut Brush, color: Color, y: f32, r: f32, n: u32, seed: u32) {
    let step = 2.0 * W / (n - 1) as f32;
    let at = |i: u32| v2(-W + i as f32 * step, y + 55.0 * (hash(seed + i) - 0.5));
    let size = |i: u32| r * (0.75 + 0.6 * hash(seed + i * 3));
    for i in 0..n {
        b.circle(at(i) - v2(0.0, 5.0), size(i), lighter(color, 0.35));
    }
    for i in 0..n {
        b.circle(at(i), size(i), color);
        b.circle(at(i) - v2(size(i) * 0.25, size(i) * 0.3), size(i) * 0.55, lighter(color, 0.16));
    }
    let low = mix(color, Color::WHITE, 0.25);
    b.gradient_quad([v2(-W, y), v2(W, y), v2(W, H), v2(-W, H)], [color, color, low, low]);
}

fn birds(b: &mut Brush, t: f32, color: Color, n: u32) {
    for i in 0..n {
        let x = wrap(-200.0 + i as f32 * 46.0 + 400.0 * hash(i / 3) + t * 24.0);
        let y = -300.0 + 130.0 * hash(i / 3 + 5) + 26.0 * hash(i + 8) + (t + i as f32).sin() * 6.0;
        let flap = (t * 5.0 + i as f32 * 1.3).sin() * 6.0;
        for s in [-1.0, 1.0] {
            let elbow = v2(x + 8.0 * s, y - 5.0 - flap * 0.5);
            b.line(v2(x, y), elbow, 3.2, color);
            b.line(elbow, v2(x + 18.0 * s, y - 1.0 + flap * 0.4), 2.4, color);
        }
    }
}

fn palm(b: &mut Brush, foot: Vector2, h: f32, lean: f32, color: Color) {
    let at = |k: f32| foot + v2(lean * h * 0.42 * k * k, -h * k);
    let n = 9;
    for i in 0..n {
        let (k, l) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        b.line(at(k), at(l), h * 0.06 * (1.3 - 0.6 * k), color);
    }
    let top = at(1.0);
    for (a, len) in
        [(-3.0, 0.4), (-2.4, 0.42), (-1.75, 0.34), (-1.2, 0.36), (-0.6, 0.43), (0.0, 0.4)]
    {
        // Fronds that droop, with ragged lower edges.
        let point = |k: f32| top + dir(a) * (h * len * k) + v2(0.0, h * 0.24 * k * k);
        for i in 0..6 {
            let (k, l) = (i as f32 / 6.0, (i + 1) as f32 / 6.0);
            b.taper(point(k), point(l), h * 0.05 * (1.1 - k), h * 0.05 * (1.05 - l), color);
            b.taper(point(l), point(l) + v2(0.0, h * 0.09 * (1.2 - l)), h * 0.03, 1.0, color);
        }
    }
    for x in [-1.0, 1.0] {
        b.circle(top + v2(x * h * 0.03, h * 0.035), h * 0.032, darker(color, 0.2));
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
