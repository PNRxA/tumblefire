//! Zones, portals, conveyor belts, cannons, lasers, magnets
//! and buttons, and what cards leave lying around:
//! mines, decoys, gravity wells, molasses and moons.

use super::blob::{Blob, Look};
use super::brush::*;
use super::terrain::Terrain;
use super::theme::{DANGER, INK};
use crate::style::colors::{PAPER, PAPER_EDGE, PAPER_WHITE, STEEL_LIGHT, YELLOW};
use godot::builtin::{Color, Vector2};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tumblefire_core::protocol::*;
use tumblefire_core::sim::{MOON_RADIUS, moon};

/// Both ends of a portal have the same colour, so that it is clear what leads where.
const PORTALS: [u32; 4] = [0xff9a3d, 0x3dc8ff, 0xa4f050, 0xff6fd8];
const WATER: u32 = 0x2aa7d8;
const HONEY: u32 = 0xe8962e;
const WELL: u32 = 0xa36bff;

pub fn portal_color(portal: usize) -> Color {
    rgb(PORTALS[portal % PORTALS.len()])
}

// ---------------------------------------------------------------- zones

/// Behind everything: what the wind blows about, and where gravity is not what it was. `dots` is
/// printed as dots, larger ones where it is more opaque. `clock` is the map's, `t` ours.
pub fn paint_zones(
    b: &mut Brush,
    dots: &mut Brush,
    glow: &mut Brush,
    map: &MapDef,
    clock: f32,
    t: f32,
) {
    for (i, z) in map.zones.iter().enumerate() {
        match z.kind {
            ZoneKind::Wind { push, .. } => {
                let strength = z.wind_at(clock).length() / push.length().max(0.1);
                wind(b, dots, z, px(push), strength, t, i as u32);
            }
            ZoneKind::Gravity { scale } => gravity(b, dots, glow, z, scale, t, i as u32),
            ZoneKind::Water => {}
        }
    }
}

/// Fat arrow of a stencil, pointing along `u`: a head with a gap between it and two bars.
fn stencil_arrow(b: &mut Brush, at: Vector2, u: Vector2, size: f32, color: Color) {
    let xf = Xf::new(at, u.y.atan2(u.x)).scale(size, size);
    b.poly(&xf.all(&[v2(0.0, -0.8), v2(0.9, 0.0), v2(0.0, 0.8)]), color);
    for x in [-0.35, -0.85] {
        let w = 0.17;
        b.poly(&xf.all(&rect_points(v2(x, 0.0), v2(w, 0.33))), color);
    }
}

/// Lines out of a comic strip with a curl at the end, arrows on the wall, and litter on the move.
fn wind(
    b: &mut Brush,
    dots: &mut Brush,
    z: &ZoneDef,
    push: Vector2,
    strength: f32,
    t: f32,
    seed: u32,
) {
    let (c, half) = (px(z.pos), px(z.half));
    let along = push.normalized_or_zero();
    let across = v2(-along.y, along.x);
    let reach = |d: Vector2| d.x.abs() * half.x + d.y.abs() * half.y;
    let (long, wide) = (reach(along), reach(across));
    let paper = rgb(PAPER);
    let at = |x: f32, y: f32| c + along * x + across * y;
    let (on, off) = (fade(paper, 0.05 + 0.13 * strength), fade(paper, 0.0));
    dots.gradient_quad(
        [at(-long, -wide), at(-long, wide), at(long, wide), at(long, -wide)],
        [on, on, off, off],
    );
    // Sprayed on the wall, so that it can be told even while there is no gust.
    let lanes = (wide / 70.0).floor().max(1.0) as i32;
    for lane in 0..lanes {
        let y = ((lane as f32 + 0.5) / lanes as f32 * 2.0 - 1.0) * wide;
        let n = (long * 2.0 / 190.0).floor().max(1.0) as i32;
        for i in 0..n {
            let x = ((i as f32 + 0.5) / n as f32 * 2.0 - 1.0) * long;
            let size = (wide / lanes as f32 * 0.5).min(34.0);
            stencil_arrow(b, at(x, y), along, size, fade(paper, 0.2 + 0.18 * strength));
        }
    }
    let speed = 0.25 + push.length() / 60.0 * 0.016;
    let n = ((long * wide) / 17000.0).clamp(5.0, 26.0) as u32;
    let inside = |p: Vector2| {
        let d = p - c;
        d.x.abs() <= half.x && d.y.abs() <= half.y
    };
    for i in 0..n {
        let k = seed * 71 + i;
        let life = t * speed * (0.7 + 0.6 * hash(k)) + hash(k + 400);
        let (lap, run) = (life.floor() as u32, life.fract());
        let lane = (hash(k * 13 + lap) * 2.0 - 1.0) * (wide - 14.0);
        let len = 90.0 + 90.0 * hash(k + 90);
        let head = (run * 2.0 - 1.0) * (long + len * 0.5);
        let sway = |x: f32| lane + (x * 0.02 + k as f32).sin() * 7.0;
        if i % 4 == 3 {
            // Somebody's homework.
            let q = at(head, sway(head) + (t * 5.0 + k as f32).sin() * 12.0);
            if inside(q) {
                let xf = Xf::new(q, t * 6.0 * (0.4 + hash(k)) + k as f32);
                let flat = 0.3 + 0.7 * (t * 7.0 + k as f32).sin().abs();
                let bit = [v2(-9.0, -7.0), v2(8.0, -8.0), v2(9.0, 6.0), v2(-7.0, 8.0)];
                let bit = bit.map(|p| xf.p(v2(p.x, p.y * flat)));
                b.poly(&inset(&bit, -2.4), rgb(INK));
                b.poly(&bit, rgb(PAPER_EDGE));
            }
            continue;
        }
        let show = (0.25 + 0.75 * strength) * (run * (1.0 - run) * 6.0).min(1.0);
        let mut path: Vec<Vector2> =
            (0..=5).map(|s| head - len * (1.0 - s as f32 / 5.0)).map(|x| at(x, sway(x))).collect();
        let side = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
        let hub = at(head, sway(head) - side * 11.0);
        path.extend((1..7).map(|s| {
            let a = side * (FRAC_PI_2 - s as f32 * 0.72);
            hub + (along * a.cos() + across * a.sin()) * (11.0 - s as f32)
        }));
        path.retain(|&p| inside(p));
        if path.len() > 2 && show > 0.05 {
            b.polyline(&path, 7.0 * show, fade(rgb(INK), 0.35 * show));
            b.polyline(&path, 3.6 * show, fade(paper, 0.4 + 0.5 * show));
        }
    }
}

/// Purple is up, blue is less, red is more.
fn gravity(
    b: &mut Brush,
    dots: &mut Brush,
    glow: &mut Brush,
    z: &ZoneDef,
    scale: f32,
    t: f32,
    seed: u32,
) {
    let (c, half) = (px(z.pos), px(z.half));
    let color = rgb(if scale < 0.0 {
        0xa45cff
    } else if scale < 1.0 {
        0x58a8ff
    } else {
        0xff6f4a
    });
    let down = if scale < 0.0 { -1.0 } else { 1.0 };
    let corner = |x: f32, y: f32| c + v2(x, y) * half;
    let whole = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
    b.gradient_quad(whole, [fade(color, 0.12); 4]);
    // The dots grow in the direction things fall in.
    let (much, little) = (fade(color, 0.62), fade(color, 0.03));
    let (at_top, at_bottom) = if down < 0.0 { (much, little) } else { (little, much) };
    dots.gradient_quad(whole, [at_top, at_top, at_bottom, at_bottom]);
    // Walls of tape that run the same way.
    let dash = 44.0;
    let n = (half.y * 2.0 / dash) as i32 + 1;
    let run = (t * 40.0 * down).rem_euclid(dash);
    for (width, c) in [(11.0, rgb(INK)), (6.0, color)] {
        for x in [-1.0, 1.0] {
            for i in -1..n {
                let from = (i as f32 * dash + run).clamp(0.0, half.y * 2.0);
                let to = (i as f32 * dash + run + dash * 0.58).clamp(0.0, half.y * 2.0);
                if to - from > 3.0 {
                    let top = corner(x, -1.0);
                    let bar =
                        rect_points(top + v2(0.0, (from + to) * 0.5), v2(width, to - from) * 0.5);
                    b.poly(&bar, c);
                }
            }
        }
    }
    // One large arrow after the other, falling (or whatever it is called up there).
    let size = (half.x * 0.4).min(38.0);
    let rows = (half.y * 2.0 / 170.0).ceil().max(1.0) as i32;
    for i in 0..rows {
        let run = (t * 0.1 * (0.6 + scale.abs()) + i as f32 / rows as f32).fract();
        let y = if down > 0.0 { run } else { 1.0 - run } * 2.0 - 1.0;
        let show = (run * (1.0 - run) * 7.0).min(1.0);
        stencil_arrow(
            b,
            corner(0.0, y * 0.9),
            v2(0.0, down),
            size,
            fade(lighter(color, 0.45), 0.5 * show),
        );
    }
    let n = (half.x * half.y / 9000.0).clamp(4.0, 16.0) as u32;
    for i in 0..n {
        let k = seed * 57 + i;
        let run = (t * 0.16 * (0.6 + scale.abs()) * (0.6 + hash(k)) + hash(k + 70)).fract();
        let y = if down > 0.0 { run } else { 1.0 - run } * 2.0 - 1.0;
        let at = corner((hash(k + 5) * 2.0 - 1.0) * 0.86, y * 0.96);
        let ends = (run * (1.0 - run) * 8.0).min(1.0);
        let r = (3.0 + 4.0 * hash(k + 8)) * ends;
        let turn = t * (hash(k + 3) - 0.5) * 3.0;
        // Crumbs that lost their way.
        let bit = star_points(at, r, r * 0.75, 3, turn);
        b.star(at, &star_points(at, r + 2.5, r * 0.75 + 2.5, 3, turn), rgb(INK), rgb(INK));
        b.star(at, &bit, lighter(color, 0.5), lighter(color, 0.5));
    }
    glow.glow(corner(0.0, down), half.x.min(half.y) * 1.3, fade(color, 0.16));
}

/// In front of everything, so that whoever is in the water looks like it.
/// `dots` as in [`paint_zones`], but over everything.
pub fn paint_water(
    b: &mut Brush,
    dots: &mut Brush,
    glow: &mut Brush,
    map: &MapDef,
    terrain: &Terrain,
    t: f32,
) {
    let water = |z: &&ZoneDef| z.kind == ZoneKind::Water;
    for z in map.zones.iter().filter(water) {
        let (c, half) = (px(z.pos), px(z.half));
        let (top, bottom) = (c.y - half.y, c.y + half.y);
        let color = rgb(WATER);
        let wave =
            |x: f32| top + (x * 0.022 + t * 1.5).sin() * 3.5 + (x * 0.051 - t * 2.1).sin() * 2.0;
        let (light, deep) = (fade(color, 0.4), fade(darker(color, 0.6), 0.66));
        let depth = |y: f32| ((y - top) / (bottom - top)).clamp(0.0, 1.0);
        let tint = |y: f32| mix(light, deep, depth(y));
        let spot = |y: f32| fade(rgb(0x0b2f42), 0.04 + 0.34 * depth(y));
        // In columns that leave out the ground. They also end at its corners, so that each piece
        // of it is either in the whole column or not at all.
        let walls: Vec<Vec<Vector2>> = terrain
            .still()
            .filter(|points| {
                let (mid, size) = bounds(points);
                (mid.x - c.x).abs() < size.x + half.x && (mid.y - c.y).abs() < size.y + half.y
            })
            .collect();
        let n = (half.x / 14.0).ceil().max(2.0) as i32;
        let mut cuts: Vec<f32> =
            (0..=n).map(|i| c.x - half.x + 2.0 * half.x * i as f32 / n as f32).collect();
        cuts.extend(walls.iter().flatten().map(|p| p.x).filter(|x| (x - c.x).abs() < half.x));
        cuts.sort_by(f32::total_cmp);
        for pair in cuts.windows(2) {
            let (l, r) = (pair[0], pair[1]);
            if r - l < 0.1 {
                continue;
            }
            let mut blocks: Vec<[f32; 4]> = walls
                .iter()
                .filter_map(|w| {
                    let ((a, b), (c, d)) = (slice(w, l + 0.02)?, slice(w, r - 0.02)?);
                    Some([a, b, c, d])
                })
                .collect();
            blocks.push([bottom; 4]);
            blocks.sort_by(|a, b| (a[0] + a[2]).total_cmp(&(b[0] + b[2])));
            let (mut yl, mut yr) = (wave(l), wave(r));
            let open = blocks[0][0] > yl && blocks[0][2] > yr;
            for [tl, bl, tr, br] in blocks {
                if tl > yl || tr > yr {
                    let (tl, tr) = (tl.max(yl), tr.max(yr));
                    let area = [v2(l, yl), v2(r, yr), v2(r, tr), v2(l, tl)];
                    b.gradient_quad(area, area.map(|p| tint(p.y)));
                    dots.gradient_quad(area, area.map(|p| spot(p.y)));
                }
                (yl, yr) = (yl.max(bl), yr.max(br));
            }
            if open {
                let (a, z) = (v2(l, wave(l)), v2(r, wave(r)));
                b.line(a - v2(0.0, 3.0), z - v2(0.0, 3.0), 4.0, fade(rgb(INK), 0.9));
                b.line(a + v2(0.0, 1.5), z + v2(0.0, 1.5), 5.0, rgb(0xe2f3f2));
                // Broken lines below it, as in a woodcut.
                for (k, down) in [(0.0f32, 13.0), (1.7, 23.0)] {
                    let on = |x: f32| (x * 0.031 + t * 0.9 + k * 2.0).sin() > 0.1 + 0.3 * k;
                    if on(l) && on(r) {
                        let low = v2(0.0, down);
                        b.line(a + low, z + low, 3.0 - 0.6 * k, fade(rgb(0xe2f3f2), 0.55));
                    }
                }
            }
        }
        glow.gradient_quad(
            [
                v2(c.x - half.x, top),
                v2(c.x + half.x, top),
                v2(c.x + half.x, top + 40.0),
                v2(c.x - half.x, top + 40.0),
            ],
            [fade(color, 0.1), fade(color, 0.1), fade(color, 0.0), fade(color, 0.0)],
        );
        for i in 0..(half.x / 55.0).ceil() as u32 {
            let life = t * (0.16 + 0.14 * hash(i + 20)) + hash(i + 40);
            let (lap, run) = (life.floor() as u32, life.fract());
            let x =
                c.x + (hash(i * 31 + lap) * 1.9 - 0.95) * half.x + (t * 2.0 + i as f32).sin() * 5.0;
            let y = bottom - (bottom - top) * run;
            let r = 2.5 + 4.0 * hash(i + 60);
            if terrain.solid(v2(x, y)).is_some() {
                continue;
            }
            b.ring(v2(x, y), r, 4.0, fade(rgb(INK), 0.45));
            b.ring(v2(x, y), r, 2.0, fade(rgb(0xe2f3f2), 0.85));
        }
    }
}

/// Where a vertical line enters and leaves a convex polygon.
fn slice(points: &[Vector2], x: f32) -> Option<(f32, f32)> {
    let mut span: Option<(f32, f32)> = None;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        if (a.x > x) != (b.x > x) {
            let y = a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
            span = Some(span.map_or((y, y), |(lo, hi)| (lo.min(y), hi.max(y))));
        }
    }
    span
}

// ---------------------------------------------------------------- portals

/// Holes that somebody tore into the wall, with a lot of colour behind them. `used` is how long
/// ago each portal was last gone through.
pub fn paint_portals(b: &mut Brush, glow: &mut Brush, map: &MapDef, used: &[f32], t: f32) {
    for (i, p) in map.portals.iter().enumerate() {
        let color = portal_color(i);
        let flare = (-used.get(i).copied().unwrap_or(9.0) * 5.0).exp();
        for (k, end) in p.ends.iter().enumerate() {
            let xf = Xf::new(px(end.pos), end.facing);
            let tall = p.half * PIXELS_PER_METRE;
            let wide = (tall * 0.28).min(26.0) * (1.0 + 0.35 * flare);
            // Light spilling out of the front.
            let cone =
                [v2(0.0, -tall), v2(0.0, tall), v2(120.0, tall * 1.25), v2(120.0, -tall * 1.25)];
            let (on, off) = (fade(color, 0.2 + 0.4 * flare), fade(color, 0.0));
            glow.gradient_quad(cone.map(|q| xf.p(q)), [on, on, off, off]);
            let seed = (i * 2 + k) as u32;
            // An oval with bites and tatters, turned by `turn` steps.
            let torn = |grow: f32, rough: f32, turn: u32| -> Vec<Vector2> {
                (0..26u32)
                    .map(|j| {
                        let a = j as f32 * TAU / 26.0;
                        let bite = rough * (hash(seed * 97 + (j + turn) % 26) - 0.5);
                        xf.p(v2(a.cos() * (wide + grow + bite), a.sin() * (tall + grow + bite)))
                    })
                    .collect()
            };
            let mid = xf.origin();
            let mut layer = |pts: &[Vector2], c: Color| b.star(mid, pts, c, c);
            layer(&torn(15.0, 13.0, 0), rgb(INK));
            layer(&torn(10.0, 13.0, 0), rgb(PAPER));
            layer(&torn(4.0, 7.0, 5), color);
            layer(&torn(-1.0, 7.0, 9), darker(color, 0.78));
            // Shreds falling into it.
            for j in 0..4 {
                let run = (t * 0.55 + j as f32 / 4.0 + k as f32 * 0.5).fract();
                let size = (1.0 - run) * 0.94;
                let c = if j % 2 == 0 { color } else { darker(color, 0.5) };
                let shape: Vec<_> = (0..16u32)
                    .map(|n| {
                        let a = n as f32 * TAU / 16.0 + run * 1.6;
                        let reach = size * if n % 2 == 0 { 1.0 } else { 0.8 };
                        xf.p(v2(a.cos() * wide * reach - wide * 0.2 * run, a.sin() * tall * reach))
                    })
                    .collect();
                b.stroke(&shape, 2.0 + 5.0 * size, fade(c, (run * 5.0).min(1.0)), true);
            }
            b.oval(&xf, v2(-wide * 0.2, 0.0), v2(wide, tall) * 0.15, lighter(color, 0.85));
            // Which ones belong together, for those who cannot tell by the colour: one pip, two, ...
            for j in 0..=i {
                let y = (j as f32 - i as f32 * 0.5) * 17.0;
                let at = xf.p(v2(-wide - 21.0, y));
                b.circle(at, 7.5, rgb(INK));
                b.circle(at, 5.0, color);
            }
            glow.glow(mid, tall * (1.5 + flare), fade(color, 0.2 + 0.5 * flare));
        }
    }
}

// ---------------------------------------------------------------- belts

/// The moving surface of a conveyor belt, over the platform it belongs to.
pub fn paint_belt(b: &mut Brush, outline: &[Vector2], xf: &Xf, belt: f32, line: Color, t: f32) {
    let sign = if area(outline) > 0.0 { 1.0 } else { -1.0 };
    let n = outline.len();
    let (rubber, slat) = (rgb(0x252224), rgb(0x55504e));
    let arrow = rgb(YELLOW);
    for i in 0..n {
        let (a, z) = (outline[i], outline[(i + 1) % n]);
        let len = (z - a).length();
        if len < 30.0 {
            continue;
        }
        let normal = v2(z.y - a.y, a.x - z.x) * (sign / len);
        // Clockwise along the edge.
        let u = v2(-normal.y, normal.x);
        let start = if (z - a).dot(u) > 0.0 { a } else { z };
        let up = xf.vec(normal).y < -0.6;
        let depth = if up { 17.0 } else { 9.0 };
        let at = |x: f32, y: f32| xf.p(start + u * x - normal * y);
        b.poly(&[at(0.0, -1.0), at(len, -1.0), at(len, depth + 4.0), at(0.0, depth + 4.0)], line);
        b.poly(&[at(2.0, 1.0), at(len - 2.0, 1.0), at(len - 2.0, depth), at(2.0, depth)], rubber);
        let gap = 30.0;
        let run = (belt * PIXELS_PER_METRE * t).rem_euclid(gap);
        for k in -1..(len / gap) as i32 + 1 {
            let x = k as f32 * gap + run;
            let (l, r) = (x.clamp(3.0, len - 3.0), (x + 4.0).clamp(3.0, len - 3.0));
            if r > l {
                b.poly(&[at(l, 1.0), at(r, 1.0), at(r, depth), at(l, depth)], slat);
            }
        }
        if !up {
            continue;
        }
        let gap = 120.0;
        let run = (belt * PIXELS_PER_METRE * t).rem_euclid(gap);
        let ahead = belt.signum() * 5.0;
        for k in -1..(len / gap) as i32 + 1 {
            let x = k as f32 * gap + run;
            for x in [x, x + 11.0] {
                if x > 12.0 && x < len - 12.0 {
                    let tip = at(x + ahead, depth * 0.5);
                    b.line(at(x - ahead, 3.5), tip, 3.5, arrow);
                    b.line(at(x - ahead, depth - 2.5), tip, 3.5, arrow);
                }
            }
        }
        b.line(at(3.0, 1.5), at(len - 3.0, 1.5), 3.0, rgb(STEEL_LIGHT));
        // Drums at the ends, that turn.
        for x in [10.0, len - 10.0] {
            let hub = at(x, depth * 0.5 + 1.0);
            b.circle(hub, 11.0, line);
            b.circle(hub, 8.0, rgb(STEEL_LIGHT));
            for k in 0..3 {
                let spoke = dir(belt * t * 6.0 + k as f32 * PI / 3.0) * 7.0;
                b.line(hub - spoke, hub + spoke, 2.4, line);
            }
            b.circle(hub, 3.0, arrow);
        }
    }
}

// ---------------------------------------------------------------- cannons

const CANNON: u32 = 0x57524f;

/// Rows of dots on the shaded side of something round that lies along x.
fn shaded(b: &mut Brush, xf: &Xf, x: (f32, f32), y: f32) {
    let n = ((x.1 - x.0) / 9.0) as i32;
    for i in 0..=n {
        for (row, r) in [(0.0, 3.3), (1.0, 2.3), (2.0, 1.4)] {
            let shift = if row == 1.0 { 4.5 } else { 0.0 };
            let at = v2(x.0 + i as f32 * 9.0 + shift, y - row * 7.0);
            if at.x < x.1 {
                b.circle(xf.p(at), r, fade(rgb(INK), 0.75));
            }
        }
    }
}

/// The barrel, behind whoever sits in it.
pub fn paint_cannons(b: &mut Brush, glow: &mut Brush, map: &MapDef, fired: &[f32], clock: f32) {
    for (c, &since) in map.cannons.iter().zip(fired) {
        let kick = (-since * 7.0).exp() * 15.0;
        let xf = Xf::new(px(c.pos), c.facing_at(clock)).shift(v2(-kick, 0.0));
        let ink = rgb(INK);
        let barrel = [v2(-34.0, -39.0), v2(50.0, -34.0), v2(50.0, 34.0), v2(-34.0, 39.0)];
        b.poly(&xf.all(&inset(&barrel, -5.0)), ink);
        b.poly(&xf.all(&barrel), rgb(0x2b2829));
        // What is left of the wait, as lamps along the barrel that go on one by one.
        let charge = c.charge_at(clock);
        for i in 0..4 {
            let lit = charge > (i as f32 + 0.5) / 4.0;
            for side in [-1.0, 1.0] {
                let at = xf.p(v2(-18.0 + i as f32 * 17.0, side * 41.0));
                b.circle(at, 8.0, ink);
                b.circle(at, 5.0, if lit { rgb(YELLOW) } else { rgb(0x6c6761) });
                if lit {
                    glow.glow(at, 20.0, fade(rgb(YELLOW), 0.45));
                }
            }
        }
        // Where it points.
        for i in 0..3 {
            let k = (clock * 1.3 + i as f32 / 3.0).fract();
            let show = (1.0 - k) * (k * 6.0).min(1.0) * (0.45 + 0.55 * charge);
            for (w, c) in [(9.0, ink), (4.5, rgb(YELLOW))] {
                let tip = 72.0 + k * 44.0;
                let arrow = [v2(tip - 11.0, -14.0), v2(tip, 0.0), v2(tip - 11.0, 14.0)];
                b.polyline(&xf.all(&arrow), w, fade(c, show));
            }
        }
        glow.glow(xf.p(v2(52.0, 0.0)), 130.0, fade(rgb(0xffb050), (-since * 6.0).exp()));
    }
}

/// The breech and the carriage, in front of them.
pub fn paint_cannon_fronts(b: &mut Brush, map: &MapDef, fired: &[f32], clock: f32) {
    for (c, &since) in map.cannons.iter().zip(fired) {
        let kick = (-since * 7.0).exp() * 15.0;
        let base = px(c.pos);
        let xf = Xf::new(base, c.facing_at(clock)).shift(v2(-kick, 0.0));
        let (ink, steel, light) = (rgb(INK), rgb(CANNON), rgb(STEEL_LIGHT));
        // The knob at the back, and a short fuse.
        b.circle(xf.p(v2(-46.0, 0.0)), 13.0, ink);
        b.circle(xf.p(v2(-46.0, 0.0)), 9.0, light);
        let cup = [v2(-36.0, -40.0), v2(2.0, -37.0), v2(-8.0, 0.0), v2(2.0, 37.0), v2(-36.0, 40.0)];
        let mid = xf.p(v2(-22.0, 0.0));
        let grown =
            [v2(-41.0, -45.0), v2(9.0, -42.0), v2(-2.0, 0.0), v2(9.0, 42.0), v2(-41.0, 45.0)];
        b.star(mid, &xf.all(&grown), ink, ink);
        b.star(mid, &xf.all(&cup), steel, steel);
        b.line(xf.p(v2(-30.0, -34.0)), xf.p(v2(-4.0, -31.0)), 5.0, light);
        shaded(b, &xf, (-31.0, -3.0), 32.0);
        for y in [-22.0, -8.0, 8.0, 22.0] {
            b.circle(xf.p(v2(-29.0, y)), 3.6, ink);
            b.circle(xf.p(v2(-29.6, y - 0.6)), 2.0, light);
        }
        // Barrier tape around the muzzle: do not stand here.
        for y in [-1.0, 1.0] {
            let ring = rect_points(v2(44.0, y * 34.0), v2(9.0, 8.0));
            b.poly(&xf.all(&inset(&ring, -4.0)), ink);
            b.poly(&xf.all(&ring), rgb(YELLOW));
            let bar = [v2(-4.0, 9.0), v2(2.0, 9.0), v2(6.0, -9.0), v2(0.0, -9.0)];
            b.poly(&xf.all(&bar.map(|q| q + v2(44.0, y * 34.0))), ink);
        }
        // A cart wheel with a star somebody sprayed on it.
        let hub = base + v2(0.0, 26.0);
        b.circle(hub, 29.0, ink);
        b.circle(hub, 24.0, rgb(0x8f8a83));
        b.circle(hub, 19.0, ink);
        b.circle(hub, 16.5, rgb(0xc23b30));
        b.poly(&star_points(hub, 14.0, 6.0, 5, -PI / 2.0), rgb(PAPER));
        for i in 0..6 {
            b.circle(hub + dir(i as f32 * TAU / 6.0 + 0.3) * 21.5, 1.9, ink);
        }
    }
}

// ---------------------------------------------------------------- lasers

pub fn paint_beams(b: &mut Brush, glow: &mut Brush, map: &MapDef, clock: f32, t: f32) {
    let red = rgb(0xff2a2f);
    for def in &map.beams {
        let (from, to) = def.ends_at(clock);
        let (from, to) = (px(from), px(to));
        let along = (to - from).normalized_or_zero();
        let phase = def.phase_at(clock);
        let warn = match phase {
            BeamPhase::On(_) => 1.0,
            BeamPhase::Off(left) => (1.0 - left / BeamDef::WARNING).max(0.0),
        };
        let across = v2(-along.y, along.x);
        let len = (to - from).length();
        if let BeamPhase::On(since) = phase {
            let snap = 1.0 + 1.4 * (-since * 9.0).exp();
            let w = BeamDef::HALF * 2.0 * PIXELS_PER_METRE * snap;
            glow.line(from, to, w * 3.4, fade(red, 0.3));
            // Teeth that run along it: it cuts, and it can be seen from the corner of an eye.
            let n = (len / 15.0).max(2.0) as i32;
            let edge = |reach: f32| -> Vec<(Vector2, Vector2)> {
                (0..=n)
                    .map(|i| {
                        let q = from + along * (len * i as f32 / n as f32);
                        let k = hash((i + 1) as u32 * 7 + (t * 24.0) as u32 * 131);
                        let out = if i == 0 || i == n { 0.4 } else { 0.8 + 0.75 * k };
                        (q + across * (reach * out), q - across * (reach * out))
                    })
                    .collect()
            };
            for (reach, c) in [(w * 0.5 + 5.0, rgb(INK)), (w * 0.5 + 1.5, red)] {
                for s in edge(reach).windows(2) {
                    b.gradient_quad([s[0].0, s[1].0, s[1].1, s[0].1], [c; 4]);
                }
            }
            b.line(from, to, w * 0.46, rgb(0xfff4ec));
        } else {
            // Where it will be: thin and still, then dashes that flicker faster and faster.
            let on = warn > 0.0 && (warn * warn * 34.0).sin() > -0.35;
            let n = (len / 26.0) as i32;
            for i in 0..n {
                let at = from + along * ((i as f32 + 0.25) * 26.0);
                if warn > 0.0 {
                    b.line(at, at + along * 14.0, 7.0 + 3.0 * warn, fade(rgb(INK), 0.7));
                    let c = if on { red } else { darker(red, 0.55) };
                    b.line(at, at + along * 14.0, 3.0 + 3.0 * warn, c);
                } else {
                    b.line(at, at + along * 7.0, 2.4, fade(red, 0.38));
                }
            }
        }
        for (at, d) in [(from, along), (to, along * -1.0)] {
            // A box in warning colours with an eye that wakes up.
            let xf = Xf::new(at, d.y.atan2(d.x));
            let body = [v2(-18.0, -19.0), v2(7.0, -13.0), v2(7.0, 13.0), v2(-18.0, 19.0)];
            b.poly(&xf.all(&inset(&body, -4.0)), rgb(INK));
            b.poly(&xf.all(&body), rgb(0x8f8a83));
            let band = [v2(-13.0, -17.8), v2(-4.0, -15.6), v2(-4.0, 15.6), v2(-13.0, 17.8)];
            b.poly(&xf.all(&band), rgb(DANGER));
            for y in [-10.0, 0.0, 10.0] {
                let bar = [v2(-13.0, y + 1.0), v2(-4.0, y - 5.0), v2(-4.0, y), v2(-13.0, y + 6.0)];
                b.poly(&xf.all(&bar), rgb(PAPER));
            }
            b.circle(xf.p(v2(6.0, 0.0)), 10.0, rgb(INK));
            b.circle(xf.p(v2(6.0, 0.0)), 6.5, mix(rgb(0x6a1a1c), rgb(0xff6a5a), warn));
            b.circle(xf.p(v2(7.0, -1.0)), 2.6, fade(rgb(PAPER), 0.35 + 0.65 * warn));
            glow.glow(xf.p(v2(6.0, 0.0)), 44.0, fade(red, 0.5 * warn));
        }
    }
}

// ---------------------------------------------------------------- magnets

const PULLS: u32 = 0xf0452f;
const PUSHES: u32 = 0x2f93e8;

/// The field; behind everything.
pub fn paint_fields(
    b: &mut Brush,
    dots: &mut Brush,
    glow: &mut Brush,
    map: &MapDef,
    clock: f32,
    t: f32,
) {
    for m in &map.magnets {
        let (at, r) = (px(m.pos), m.radius * PIXELS_PER_METRE);
        let k = m.strength_at(clock) * m.pull.signum();
        let color = rgb(if k >= 0.0 { PULLS } else { PUSHES });
        let strong = k.abs();
        dots.glow(at, r, fade(color, 0.12 + 0.55 * strong));
        glow.glow(at, r * 0.6, fade(color, 0.12 * strong));
        let dashes = (r / 14.0) as i32;
        for i in 0..dashes {
            let a = (i as f32 + t * 0.15) * TAU / dashes as f32;
            b.arc(at, r - 3.0, 8.0, a, a + 0.55 * TAU / dashes as f32, fade(rgb(INK), 0.4));
            b.arc(at, r - 3.0, 4.0, a, a + 0.55 * TAU / dashes as f32, fade(color, 0.8));
        }
        // Arrowheads on their way in, or out.
        for i in 0..24 {
            let a = i as f32 * TAU / 12.0 + if i >= 12 { TAU / 24.0 } else { 0.0 };
            let run = (t * 0.55 + if i >= 12 { 0.5 } else { 0.0 }).fract();
            let reach = if k >= 0.0 { 1.0 - run } else { run };
            let q = at + dir(a) * (r * (0.17 + 0.78 * reach));
            let show = strong * (run * (1.0 - run) * 4.0);
            let back = dir(a) * if k >= 0.0 { 13.0 } else { -13.0 };
            let side = v2(-back.y, back.x) * 0.75;
            let head = [q, q + back + side, q + back * 0.6, q + back - side];
            b.star(
                q + back * 0.5,
                &inset(&head, -3.0),
                fade(rgb(INK), 0.6 * show),
                fade(rgb(INK), 0.6 * show),
            );
            b.star(q + back * 0.5, &head, fade(color, show), fade(color, show));
        }
    }
}

/// The thing itself: a horseshoe that trembles, more so just before it changes its mind.
pub fn paint_magnets(b: &mut Brush, glow: &mut Brush, map: &MapDef, clock: f32, t: f32) {
    for m in &map.magnets {
        let k = m.strength_at(clock) * m.pull.signum();
        let color = mix(rgb(PUSHES), rgb(PULLS), k * 0.5 + 0.5);
        let tremble = v2((t * 67.0).sin(), (t * 83.0).cos()) * (3.0 * (1.0 - k.abs()));
        let xf = Xf::at(px(m.pos) + tremble).rotate((t * 1.1).sin() * 0.12);
        let mut path = vec![v2(-19.0, 25.0), v2(-19.0, -2.0)];
        path.extend((1..12).map(|i| {
            let a = PI + PI * i as f32 / 12.0;
            v2(a.cos() * 19.0, -2.0 + a.sin() * 19.0)
        }));
        path.extend([v2(19.0, -2.0), v2(19.0, 25.0)]);
        let path = xf.all(&path);
        b.stroke(&path, 33.0, rgb(INK), false);
        b.stroke(&path, 27.0, rgb(PAPER_WHITE), false);
        b.stroke(&path, 23.0, rgb(INK), false);
        b.stroke(&path, 17.0, color, false);
        for x in [-19.0, 19.0] {
            let pole = rect_points(v2(x, 24.0), v2(9.0, 7.5));
            b.poly(&xf.all(&inset(&pole, -4.0)), rgb(INK));
            b.poly(&xf.all(&pole), rgb(STEEL_LIGHT));
        }
        // Dents, and dots on the dark side.
        for (x, y, r) in [(24.0, 4.0, 2.8), (24.0, 12.0, 2.2), (20.0, 8.0, 2.2), (22.0, -6.0, 2.2)]
        {
            b.circle(xf.p(v2(x, y)), r, fade(rgb(INK), 0.65));
        }
        let shine = [v2(-23.0, -4.0), v2(-17.0, -16.0), v2(-7.0, -22.0)];
        b.polyline(&xf.all(&shine), 3.5, fade(Color::WHITE, 0.8));
        // Sparks between the poles say which way: towards each other, or apart.
        for i in 0..2 {
            let run = (t * 1.7 + i as f32 * 0.5).fract();
            let far = if k >= 0.0 { 1.0 - run } else { run };
            let y = 40.0 + 15.0 * far;
            let half = 17.0 + 7.0 * far;
            let zig =
                [v2(-half, y), v2(-half * 0.4, y - 5.0), v2(half * 0.2, y + 5.0), v2(half, y)];
            let show = k.abs() * (run * (1.0 - run) * 4.0);
            b.polyline(&xf.all(&zig), 6.0, fade(rgb(INK), show * 0.8));
            b.polyline(&xf.all(&zig), 3.0, fade(lighter(color, 0.5), show));
        }
        glow.glow(xf.origin(), 78.0, fade(color, 0.22));
    }
}

// ---------------------------------------------------------------- buttons

const PLATES: [u32; 4] = [0xffd23f, 0x5fe3a1, 0xff8fd8, 0x7fb4ff];

/// Of a button and of all that it moves.
pub fn plate_color(plate: usize) -> Color {
    rgb(PLATES[plate % PLATES.len()])
}

pub fn paint_plates(b: &mut Brush, glow: &mut Brush, map: &MapDef, states: &[PlateState]) {
    for (i, def) in map.plates.iter().enumerate() {
        let down = states.iter().any(|s| s.index as usize == i && s.down > 0);
        let color = plate_color(i);
        let half = px(def.half);
        let xf = Xf::new(px(def.pos), def.rot);
        // A fat button on a steel plate. Pressed, it is nearly flush, and its lamps are on.
        let foot = rect_points(v2(0.0, half.y - 3.0), v2(half.x + 11.0, 6.0));
        let top = if down { half.y - 12.0 } else { (-half.y).min(half.y - 24.0) };
        let cap = [
            v2(-half.x + 7.0, top),
            v2(half.x - 7.0, top),
            v2(half.x, top + 7.0),
            v2(half.x, half.y - 6.0),
            v2(-half.x, half.y - 6.0),
            v2(-half.x, top + 7.0),
        ];
        b.poly(&xf.all(&inset(&cap, -4.0)), rgb(INK));
        b.poly(&xf.all(&cap), if down { darker(color, 0.12) } else { color });
        let shine = [v2(-half.x + 11.0, top + 4.0), v2(half.x * 0.3, top + 4.0)];
        b.line(xf.p(shine[0]), xf.p(shine[1]), 3.0, fade(Color::WHITE, 0.85));
        if !down {
            for k in 0..(half.x / 5.0) as i32 {
                let x = half.x - 7.0 - k as f32 * 7.0;
                let r = 2.6 - 0.35 * k as f32;
                if r > 0.8 {
                    b.circle(xf.p(v2(x, half.y - 11.0)), r, fade(rgb(INK), 0.55));
                }
            }
        }
        b.poly(&xf.all(&inset(&foot, -4.0)), rgb(INK));
        b.poly(&xf.all(&foot), rgb(0x8f8a83));
        for s in [-1.0, 1.0] {
            let at = xf.p(v2(s * (half.x + 4.0), half.y - 3.0));
            b.circle(at, 4.6, rgb(INK));
            b.circle(at, 2.8, if down { rgb(0xfff4c8) } else { rgb(0x4c4a4b) });
            if down {
                // Click.
                for a in [0.35, 0.9, 1.4] {
                    let d = xf.vec(v2(s * f32::sin(a), -f32::cos(a)));
                    b.taper(at + d * 13.0, at + d * 25.0, 4.0, 1.5, rgb(PAPER));
                }
            }
        }
        glow.glow(xf.origin(), half.x * 1.5, fade(color, if down { 0.45 } else { 0.08 }));
    }
}

// ---------------------------------------------------------------- gadgets

/// What cards leave lying around. `behind` is for what others walk in front of.
pub fn paint_gadgets(
    gadgets: &[GadgetState],
    look: impl Fn(PlayerId) -> Option<Look>,
    behind: &mut Brush,
    b: &mut Brush,
    glow: &mut Brush,
    t: f32,
) {
    for g in gadgets {
        let Some(look) = look(g.owner) else { continue };
        let (at, r) = (px(g.pos.get()), g.radius.get() * PIXELS_PER_METRE);
        let left = g.ticks as f32 / tumblefire_core::TICK_RATE as f32;
        // Going, going ...
        let alpha = if left < 1.0 { 0.45 + 0.4 * (t * 24.0).sin() } else { 1.0 };
        match g.kind {
            GadgetKind::Mine => mine(b, glow, at, r, look.color, t),
            GadgetKind::Decoy => {
                // A cardboard cutout on a little stand.
                let foot = at + v2(0.0, r);
                for (w, c) in [(10.0, rgb(INK)), (5.0, rgb(0xcf9657))] {
                    b.line(foot - v2(r * 0.75, 1.0), foot + v2(r * 0.75, -1.0), w, c);
                }
                b.ring(at, r + 5.0, 5.0, rgb(0xf3e3c3));
                Blob::cutout(g.owner, look, at, r, t).paint(&mut Brush::default(), b, glow);
                b.arc(at, r + 5.0, 2.5, 0.0, TAU, fade(rgb(INK), 0.5));
            }
            GadgetKind::Well => {
                let color = rgb(WELL);
                for i in 0..5 {
                    let run = (t * 0.7 + i as f32 / 5.0).fract();
                    let c = fade(color, 0.5 * alpha * (run * (1.0 - run) * 4.0));
                    let size = r * (1.0 - run);
                    let a = t * 3.0 + run * 7.0;
                    behind.arc(at, size, 10.0, a, a + 4.2, fade(rgb(INK), 0.6 * c.a));
                    behind.arc(at, size, 5.0, a, a + 4.2, c);
                }
                glow.glow(at, r, fade(color, 0.45 * alpha));
                let core = 17.0 + 2.5 * (t * 9.0).sin();
                let rim = |grow: f32| star_points(at, core + grow + 5.0, core + grow, 11, -t * 2.0);
                b.star(at, &rim(9.0), rgb(INK), rgb(INK));
                b.star(at, &rim(5.0), rgb(PAPER_WHITE), rgb(PAPER_WHITE));
                b.star(at, &rim(1.0), color, color);
                b.circle(at, core, rgb(0x120a1f));
                for i in 0..3 {
                    let a = -t * 7.0 + i as f32 * TAU / 3.0;
                    b.arc(at, core + 11.0, 4.0, a, a + 1.2, look.color);
                }
            }
            GadgetKind::Molasses => {
                let honey = rgb(HONEY);
                let edge: Vec<Vector2> = (0..36)
                    .map(|i| {
                        let a = i as f32 * TAU / 36.0;
                        let wobble = (a * 5.0 + t * 1.3).sin() * 0.03 + (a * 3.0 - t).sin() * 0.03;
                        at + dir(a) * r * (0.97 + wobble)
                    })
                    .collect();
                behind.poly(&edge, fade(honey, 0.42 * alpha));
                behind.stroke(&edge, 11.0, fade(rgb(INK), 0.75 * alpha), true);
                behind.stroke(&edge, 6.0, fade(lighter(honey, 0.2), alpha), true);
                for i in 0..9 {
                    let a = hash(i + 4) * TAU;
                    let q = at + dir(a) * r * 0.85 * hash(i + 9).sqrt();
                    let grow = 0.5 + 0.5 * (t * 1.7 + i as f32 * 1.9).sin();
                    behind.circle(q, 5.0 + 9.0 * grow, fade(darker(honey, 0.25), 0.4 * alpha));
                    behind.circle(
                        q - v2(2.0, 3.0),
                        2.0 + 3.0 * grow,
                        fade(lighter(honey, 0.7), 0.6 * alpha),
                    );
                }
                behind.arc(at, r * 0.8, 7.0, PI * 1.1, PI * 1.4, fade(Color::WHITE, 0.4 * alpha));
            }
        }
    }
}

fn mine(b: &mut Brush, glow: &mut Brush, at: Vector2, r: f32, owner: Color, t: f32) {
    let foot = at + v2(0.0, 6.0);
    let blink = (t * 5.0).sin() > 0.4;
    let dome = |r: f32| -> Vec<Vector2> {
        (0..=14).map(|i| foot + dir(PI + PI * i as f32 / 14.0) * v2(r * 1.35, r)).collect()
    };
    b.poly(&dome(r + 8.5), rgb(INK));
    b.poly(&dome(r + 5.5), rgb(PAPER_WHITE));
    b.poly(&dome(r + 2.5), rgb(INK));
    b.poly(&dome(r - 1.0), rgb(0x6c6761));
    b.poly(&rect_points(foot - v2(0.0, 1.0), v2(r * 1.45, 5.5)), rgb(INK));
    b.poly(&rect_points(foot - v2(0.0, 1.0), v2(r * 1.4, 3.5)), owner);
    b.arc(foot, r * 0.8, 3.5, PI * 1.15, PI * 1.45, fade(Color::WHITE, 0.7));
    for i in 0..3 {
        b.circle(foot + v2(r * (0.35 + 0.27 * i as f32), -7.0), 2.4, rgb(INK));
    }
    let lamp = foot - v2(0.0, r + 3.0);
    b.circle(lamp, 8.0, rgb(INK));
    b.circle(lamp, 5.0, if blink { rgb(DANGER) } else { rgb(0x7a2430) });
    if blink {
        b.circle(lamp - v2(1.5, 1.5), 1.8, Color::WHITE);
        glow.glow(lamp, 44.0, fade(rgb(DANGER), 0.8));
    }
}

/// `tick` is when the player's position is from.
pub fn paint_moons(b: &mut Brush, id: PlayerId, blob: &Blob, tick: f64) {
    let scale = PIXELS_PER_METRE;
    let centre = tumblefire_core::Vec2 { x: blob.pos.x / scale, y: blob.pos.y / scale };
    let n = blob.look.moons;
    for i in 0..n {
        let at = |back: f64| px(moon(id, centre, blob.radius / scale, i, n, tick - back));
        for k in (1..6).rev() {
            let c = fade(lighter(blob.look.color, 0.4), 0.3 - 0.05 * k as f32);
            b.circle(at(k as f64 * 1.4), 10.0 - 1.4 * k as f32, c);
        }
        let (p, r) = (at(0.0), MOON_RADIUS * scale);
        b.circle(p, r + 6.5, rgb(INK));
        b.circle(p, r + 4.0, rgb(PAPER_WHITE));
        b.circle(p, r + 1.5, rgb(INK));
        b.circle(p, r - 1.0, mix(rgb(PAPER), blob.look.color, 0.35));
        b.circle(p + v2(0.35, 0.3) * r, r * 0.55, rgb(0x9b958a));
        b.circle(p - v2(0.3, 0.35) * r, r * 0.24, rgb(0x9b958a));
        b.circle(p + v2(0.4, -0.3) * r, r * 0.16, rgb(0x7d776e));
    }
}

/// Between a tongue in flight and the mouth it came from.
pub fn paint_tongue(b: &mut Brush, from: Vector2, to: Vector2, t: f32) {
    let way = to - from;
    let side = v2(-way.y, way.x).normalized_or_zero();
    let points: Vec<Vector2> = (0..=10)
        .map(|i| {
            let k = i as f32 / 10.0;
            from + way * k + side * ((k * 9.0 + t * 40.0).sin() * 7.0 * (k * (1.0 - k) * 4.0))
        })
        .collect();
    b.polyline(&points, 14.0, rgb(INK));
    b.polyline(&points, 8.0, rgb(0xff7f9f));
    b.polyline(&points, 2.5, fade(rgb(0xffd0dc), 0.8));
}

// ---------------------------------------------------------------- bookkeeping

/// Who is in the water, and who comes and goes. The pictures and the sounds each have one.
#[derive(Default)]
pub struct Wet(BTreeMap<PlayerId, bool>);

impl Wet {
    /// `water`: how deep somebody is in it now. Returns whether they are wet, if that has just
    /// changed. Where somebody is seen for the first time is no news.
    pub fn crossed(&mut self, id: PlayerId, water: f32) -> Option<bool> {
        let was = self.0.get(&id).copied();
        let now = if was == Some(true) { water > 0.02 } else { water > 0.25 };
        self.0.insert(id, now);
        was.filter(|was| *was != now).map(|_| now)
    }
    /// Somebody is dead, or starts somewhere else: they did not get there through the surface.
    pub fn forget(&mut self, id: PlayerId) {
        self.0.remove(&id);
    }
}

/// Seconds since each portal was used, and who is wet.
#[derive(Default)]
pub struct Elements {
    pub portals: Vec<f32>,
    /// Seconds since each cannon went off.
    pub cannons: Vec<f32>,
    pub wet: Wet,
}

impl Elements {
    pub fn new(map: &MapDef) -> Self {
        Self {
            portals: vec![9.0; map.portals.len()],
            cannons: vec![9.0; map.cannons.len()],
            wet: Wet::default(),
        }
    }
    pub fn update(&mut self, dt: f32) {
        self.portals.iter_mut().chain(&mut self.cannons).for_each(|p| *p += dt);
    }
    pub fn used(&mut self, portal: usize) {
        if let Some(p) = self.portals.get_mut(portal) {
            *p = 0.0;
        }
    }
}

/// Middle of a platform and half its size, for effects.
pub fn extent(terrain: &Terrain, index: usize) -> Option<(Vector2, Vector2)> {
    let piece = terrain.pieces.get(index)?;
    let (mid, half) = bounds(&piece.xf.all(piece.local_outline()));
    Some((mid, half))
}

/// Direction as an angle in screen space, for effects at portals.
pub fn facing(end: &PortalEnd) -> Vector2 {
    dir(end.facing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices() {
        let square = [v2(0.0, 0.0), v2(4.0, 0.0), v2(4.0, 2.0), v2(0.0, 2.0)];
        assert_eq!(slice(&square, 1.0), Some((0.0, 2.0)));
        assert_eq!(slice(&square, 5.0), None);
    }

    #[test]
    fn splashes_once_per_crossing() {
        let mut wet = Wet::default();
        let seen = [0.0, 0.1, 0.4, 0.1, 0.3, 0.0, 0.2].map(|w| wet.crossed(1, w));
        assert_eq!(seen, [None, None, Some(true), None, None, Some(false), None]);
    }

    #[test]
    fn whoever_dies_in_the_water_does_not_climb_out_of_it() {
        let mut wet = Wet::default();
        assert_eq!([0.0, 1.0].map(|w| wet.crossed(1, w)), [None, Some(true)]);
        wet.forget(1);
        // Back on dry land, and in again.
        assert_eq!([0.0, 0.0, 1.0].map(|w| wet.crossed(1, w)), [None, None, Some(true)]);
        // Or back in the water.
        wet.forget(1);
        assert_eq!([1.0, 0.0].map(|w| wet.crossed(1, w)), [None, Some(false)]);
    }
}
