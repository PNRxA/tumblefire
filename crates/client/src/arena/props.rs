//! Dynamic props and the joints between them.

use super::brush::*;
use super::layers::Flock;
use super::terrain::shade;
use super::theme::*;
use crate::style::colors::{PAPER, RUST, TAPE, YELLOW};
use crate::style::ink::doodle;
use crate::view::{Frame, PropView, View};
use godot::builtin::{Color, Vector2};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use tumblefire_core::Vec2;
use tumblefire_core::protocol::*;

const LINE: f32 = 4.0;
const SHADOW: Vector2 = v2(8.0, 11.0);

/// Main colours of a prop, for debris too.
pub fn material(def: &PropDef) -> [Color; 2] {
    let c = |light, dark| [rgb(light), rgb(dark)];
    match (def.kind, def.material) {
        (PropKind::ExplosiveBarrel, _) => c(0xe8382e, 0x9c2320),
        (PropKind::Barrel, Material::Metal) => c(0x5f86a8, 0x3c5a78),
        (PropKind::Spinner, Material::Metal) => c(YELLOW, 0xb97f1c),
        (_, Material::Wood) => c(WOOD, 0x9a6538),
        (_, Material::Metal) => c(STEEL, 0x6c6761),
        (_, Material::Stone) => c(0x9c9088, 0x6d625e),
        (_, Material::Glass) => c(0xc9f1fb, 0x86c8de),
        (_, Material::Ice) => c(0xb9e9fb, 0x6bb2da),
        (_, Material::Rubber) => c(0x4a4648, 0x2a2729),
    }
}

struct Sprite {
    /// How broken the mesh looks, 0..=3.
    stage: u8,
    mesh: Brush,
    outline: Vec<Vector2>,
    /// 1 right after being hit.
    flash: f32,
    hp: f32,
    /// Seconds until it blows up.
    fuse: Option<f32>,
}

#[derive(Default)]
pub struct Props {
    sprites: BTreeMap<PropId, Sprite>,
}

impl Props {
    pub fn clear(&mut self) {
        self.sprites.clear();
    }
    pub fn hit(&mut self, id: PropId) {
        if let Some(s) = self.sprites.get_mut(&id) {
            s.flash = 1.0;
        }
    }

    /// It will blow up in `seconds`.
    pub fn prime(&mut self, id: PropId, seconds: f32) {
        if let Some(s) = self.sprites.get_mut(&id) {
            s.fuse = Some(seconds);
        }
    }

    pub fn update(&mut self, view: &View, props: &[PropView], line: Color, dt: f32) {
        for p in props {
            let Some(def) = view.prop_defs.get(&p.state.id) else { continue };
            let hp = p.state.hp.get();
            let stage = ((1.0 - hp) * 4.0).min(3.0) as u8;
            let old = self.sprites.get(&p.state.id);
            if old.is_none_or(|s| s.stage != stage) {
                let sprite = Sprite {
                    stage,
                    mesh: paint(def, line, stage, p.state.id as u32),
                    outline: soft_outline(&def.shape, 5.0),
                    flash: old.map_or(0.0, |s| s.flash),
                    hp,
                    fuse: old.and_then(|s| s.fuse),
                };
                self.sprites.insert(p.state.id, sprite);
            }
            let s = self.sprites.get_mut(&p.state.id).expect("just added");
            s.hp = hp;
            s.flash = (s.flash - dt * 7.0).max(0.0);
            s.fuse = s.fuse.map(|f| f - dt).filter(|&f| f > -0.5);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        view: &View,
        frame: &Frame,
        shadow: &mut Brush,
        flock: &mut Flock,
        b: &mut Brush,
        glow: &mut Brush,
        t: f32,
    ) {
        for p in &frame.props {
            let Some(s) = self.sprites.get(&p.state.id) else { continue };
            let Some(def) = view.prop_defs.get(&p.state.id) else { continue };
            let xf = Xf::new(px(p.pos), p.rot);
            let cast: Vec<_> = s.outline.iter().map(|&q| xf.p(q) + SHADOW).collect();
            shadow.poly(&cast, shade());
            let mut tint = (Color::WHITE, s.flash * 0.7);
            if def.kind == PropKind::ExplosiveBarrel && s.hp < 0.999 {
                // Ticking faster the closer it is to blowing up.
                let beat = (t * (5.0 + 22.0 * (1.0 - s.hp))).sin().max(0.0);
                tint = (rgb(0xffe9a0), (beat * 0.7).max(tint.1));
                glow.glow(xf.origin(), 95.0, fade(rgb(FIRE), 0.25 + 0.45 * beat));
            }
            if let Some(fuse) = s.fuse {
                let beat = (t * (16.0 + 30.0 * (1.0 - fuse).max(0.0))).sin() * 0.5 + 0.5;
                tint = (rgb(DANGER), (0.25 + 0.6 * beat).max(tint.1));
                glow.glow(xf.origin(), 110.0, fade(rgb(FIRE), 0.35 + 0.5 * beat));
            }
            // In steps, as every new look has to be uploaded.
            let step = (tint.1 * 6.0).round();
            let look = s.stage as u32 + 4 * (step as u32) + 64 * s.fuse.is_some() as u32;
            flock.show(p.state.id as u32, look, &xf, |layer| {
                let mut mesh = Brush::default();
                mesh.append_tinted(&s.mesh, Xf::IDENTITY, tint.0, step / 6.0);
                mesh.wear(0);
                layer.show(&mesh);
            });
            if s.fuse.is_some() {
                let top = s.outline.iter().map(|&q| xf.p(q).y).fold(f32::MAX, f32::min);
                let (foot, tip) = (v2(xf.origin().x, top), v2(xf.origin().x + 7.0, top - 17.0));
                b.line(foot, tip, 7.0, rgb(INK));
                b.line(foot, tip, 3.5, rgb(PAPER));
                b.star(tip, &star_points(tip, 18.0, 9.0, 5, t * 20.0), rgb(INK), rgb(INK));
                b.star(tip, &star_points(tip, 13.0, 5.0, 5, t * 20.0), Color::WHITE, rgb(0xffb03a));
            }
        }
        joints(view, frame, b);
    }
}

/// Everything on a map where it starts, for a picture.
pub fn paint_all(map: &MapDef, line: Color, shadow: &mut Brush, b: &mut Brush) {
    for (i, def) in map.props.iter().enumerate() {
        let xf = Xf::new(px(def.pos), def.rot);
        let cast: Vec<_> =
            soft_outline(&def.shape, 5.0).iter().map(|&q| xf.p(q) + SHADOW).collect();
        shadow.poly(&cast, shade());
        b.append(&paint(def, line, 0, i as u32), xf);
    }
}

fn paint(def: &PropDef, line: Color, stage: u8, seed: u32) -> Brush {
    let mut b = Brush::default();
    let raw = outline(&def.shape);
    let hull = soft_outline(&def.shape, 5.0);
    let inner = inset(&hull, LINE);
    let (mid, half) = bounds(&raw);
    let [light, dark] = material(def);
    let rect = |x: f32, y: f32, w: f32, h: f32| rect_points(mid + v2(x, y), v2(w, h));
    let wide = half.x >= half.y;
    // Unit vector and length of the long side, for elongated things.
    let (u, long, short) =
        if wide { (v2(1.0, 0.0), half.x, half.y) } else { (v2(0.0, 1.0), half.y, half.x) };
    let side = v2(-u.y, u.x);

    use {Material::*, PropKind::*};
    match (def.kind, def.material) {
        (ChainLink, _) => {
            // Oval ring; the hole shows what is behind.
            let w = short.max(6.0);
            let ring: Vec<_> = (0..20)
                .map(|i| {
                    let d = dir(i as f32 * TAU / 20.0);
                    mid + u * d.x * (long - w * 0.2).max(w) + side * d.y * w * 0.8
                })
                .collect();
            b.stroke(&ring, w * 0.75 + 5.0, line, true);
            b.stroke(&ring, w * 0.75, dark, true);
            b.stroke(&ring, w * 0.3, light, true);
            return b;
        }
        (Crate, Wood) => {
            b.poly(&hull, line);
            b.poly(&inner, light);
            let planks = ((half.y * 2.0) / 20.0).round().max(2.0) as i32;
            for i in 0..planks {
                let h = half.y / planks as f32;
                let y = -half.y + h * (2 * i + 1) as f32;
                if i % 2 == 1 {
                    b.poly(&clip(&rect(0.0, y, half.x, h), &inner), mix(light, dark, 0.28));
                }
                let seam = rect(0.0, y + h, half.x, 1.2);
                b.poly(&clip(&seam, &inner), fade(darker(dark, 0.3), 0.8));
            }
            let w = (half.x.min(half.y) * 0.22).clamp(4.0, 9.0);
            // brace with a dark edge
            for (w, c) in [(w + 2.5, darker(dark, 0.25)), (w, lighter(light, 0.12))] {
                let d = v2(half.x, -half.y).normalized_or_zero();
                let n = v2(-d.y, d.x) * w;
                let e = v2(half.x, -half.y);
                b.poly(&clip(&[mid - e - n, mid + e - n, mid + e + n, mid - e + n], &inner), c);
            }
            let frame = [
                rect(0.0, -half.y + w, half.x, w),
                rect(0.0, half.y - w, half.x, w),
                rect(-half.x + w, 0.0, w, half.y),
                rect(half.x - w, 0.0, w, half.y),
            ];
            for f in &frame {
                b.poly(&clip(&inset(f, -2.0), &inner), darker(dark, 0.25));
            }
            for (i, f) in frame.iter().enumerate() {
                b.poly(
                    &clip(f, &inner),
                    if i == 1 { mix(light, dark, 0.35) } else { lighter(light, 0.14) },
                );
            }
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let q = mid + v2(sx * (half.x - w - 1.0), sy * (half.y - w - 1.0));
                if distance_to(&inner, q).0 < -3.0 {
                    b.circle(q, 2.6, line);
                }
            }
            crate_mark(&mut b, mid, half, w, seed);
        }
        (Plank, Wood) => {
            b.poly(&hull, line);
            b.poly_with(&inner, |p| {
                if (p - mid).dot(side) * if wide { 1.0 } else { -1.0 } < 0.0 {
                    lighter(light, 0.16)
                } else {
                    light
                }
            });
            for i in 0..(long / 26.0) as u32 {
                let q = mid
                    + u * ((hash(seed + i * 3) * 2.0 - 1.0) * long * 0.85)
                    + side * ((hash(seed + i) * 1.4 - 0.7) * short);
                let len = 12.0 + 22.0 * hash(seed + i * 7);
                let grain = [
                    q - u * len - side,
                    q + u * len - side,
                    q + u * len + side,
                    q - u * len + side,
                ];
                b.poly(&clip(&grain, &inner), fade(dark, 0.75));
            }
            for s in [-1.0, 1.0] {
                for k in [12.0, 24.0] {
                    b.circle(mid + u * s * (long - k), (short * 0.3).min(3.2), line);
                }
            }
            // A bite out of the edge, and a stripe of paint that has nothing to do with anything.
            if long > 60.0 {
                let x = (hash(seed + 5) - 0.5) * long;
                let edge = if hash(seed + 6) > 0.5 { 1.0 } else { -1.0 };
                let p = |a: f32, h: f32| mid + u * (x + a) + side * (h * edge);
                b.poly(&clip(&[p(-9.0, short), p(-3.0, short * 0.45), p(8.0, short)], &hull), line);
                let x = x - long * 0.45;
                let p = |a: f32, h: f32| mid + u * (x + a) + side * h;
                let band = [p(0.0, -short), p(14.0, -short), p(18.0, short), p(4.0, short)];
                b.poly(&clip(&band, &inner), rgb(0xe8e0cf));
            }
        }
        (Barrel | ExplosiveBarrel, _) => {
            b.poly(&hull, line);
            // Shading across the drum, light on the left.
            b.poly_with(&inner, |p| {
                let k = (p - mid).dot(side) / short.max(1.0);
                let k = if wide { k } else { -k };
                if k < 0.0 { mix(light, lighter(light, 0.2), -k) } else { mix(light, dark, k) }
            });
            let ball = matches!(def.shape, Shape::Ball { .. });
            if def.kind == PropKind::ExplosiveBarrel {
                let band = if ball {
                    rect(0.0, 0.0, half.x, half.y * 0.36)
                } else {
                    let (w, h) = (u * long * 0.36, side * short);
                    [mid - w - h, mid + w - h, mid + w + h, mid - w + h]
                };
                let band = clip(&band, &inner);
                b.poly(&band, rgb(YELLOW));
                let across = if ball { v2(1.0, 0.0) } else { side };
                let lean = if ball { v2(0.0, 1.0) } else { u };
                let reach = if ball { half.x } else { short };
                let mut x = -reach - 24.0;
                while x < reach + 24.0 {
                    let q = mid + across * x;
                    let l = lean * long.min(40.0);
                    let stripe =
                        [q - l, q - l + across * 9.0, q + l + across * 33.0, q + l + across * 24.0];
                    b.poly(&clip(&stripe, &band), rgb(INK));
                    x += 19.0;
                }
                // flame badge
                let s = (short * 0.62).clamp(8.0, 17.0);
                let (c, xf) = (mid, Xf::at(mid));
                b.circle(c, s + 3.0, rgb(INK));
                b.circle(c, s, rgb(PAPER));
                let flame = [
                    v2(0.0, -0.8),
                    v2(0.42, -0.1),
                    v2(0.4, 0.4),
                    v2(0.0, 0.65),
                    v2(-0.4, 0.4),
                    v2(-0.3, -0.2),
                ];
                b.poly(&xf.scale(s, s).all(&flame), rgb(DANGER));
                b.oval(&xf, v2(0.0, s * 0.3), v2(s * 0.18, s * 0.26), rgb(YELLOW));
            }
            if def.kind == PropKind::Barrel {
                rust(&mut b, &inner, seed);
            }
            let rib = line;
            if ball {
                b.ring(mid, half.x * 0.78, 3.0, rib);
            } else {
                for k in [-0.55, 0.55, -0.94, 0.94] {
                    let q = mid + u * (long * k);
                    let bar = [
                        q - side * short - u * 2.2,
                        q + side * short - u * 2.2,
                        q + side * short + u * 2.2,
                        q - side * short + u * 2.2,
                    ];
                    b.poly(&clip(&bar, &inner), rib);
                    let bar = bar.map(|p| p - u * 3.2);
                    b.poly(&clip(&bar, &inner), fade(Color::WHITE, 0.4));
                }
            }
        }
        (Spinner, Wood) => {
            // Windmill sails: a beam with slats and cloth towards both ends.
            b.poly(&hull, line);
            b.poly(&inner, light);
            let beam = |x0: f32, x1: f32, h: f32| {
                let (p, q, w) = (mid + u * x0, mid + u * x1, side * h);
                clip(&[p - w, q - w, q + w, p + w], &inner)
            };
            for s in [-1.0, 1.0] {
                b.poly(&beam(s * long * 0.24, s * long, short), rgb(0xd9cdb2));
                b.poly(&beam(s * long * 0.8, s * long * 0.92, short), rgb(DANGER));
                let slats = ((long * 0.76) / 24.0) as i32;
                for i in 0..=slats {
                    let x = long * (0.24 + 0.76 * i as f32 / slats.max(1) as f32);
                    b.poly(&beam(s * (x - 1.6), s * (x + 1.6), short), fade(dark, 0.8));
                }
            }
            // Holes in the cloth, and a patch.
            for i in 0..4u32 {
                let x =
                    long * (0.34 + 0.4 * hash(seed + i * 3)) * if i % 2 == 0 { 1.0 } else { -1.0 };
                let y = side * (short * 0.55 * if i < 2 { 1.0 } else { -1.0 });
                let r = (short * 0.26).min(6.0) * (0.7 + 0.6 * hash(seed + i));
                b.poly(&star_points(mid + u * x + y, r, r * 0.6, 5, i as f32), line);
            }
            b.poly(&beam(-long, long, 4.4), line);
            b.poly(&beam(-long, long, 2.4), light);
        }
        (Spinner, _) => {
            b.poly(&hull, line);
            b.poly(&inner, rgb(0x6c6761));
            let shine = [
                mid - u * long - side * short,
                mid + u * long - side * short,
                mid + u * long - side * short * 0.3,
                mid - u * long - side * short * 0.3,
            ];
            b.poly(&clip(&shine, &inner), rgb(STEEL));
            // hazard stripes at both ends
            for s in [-1.0, 1.0] {
                let (from, to) = (long * 0.62, long);
                let end = [
                    mid + u * s * from - side * short,
                    mid + u * s * to - side * short,
                    mid + u * s * to + side * short,
                    mid + u * s * from + side * short,
                ];
                let end = clip(&end, &inner);
                b.poly(&end, light);
                let mut x = from - 2.0 * short;
                while x < to {
                    let q = mid + u * s * x;
                    let l = u * s * 2.0 * short;
                    let stripe = [
                        q - side * short,
                        q + u * s * 9.0 - side * short,
                        q + l + u * s * 9.0 + side * short,
                        q + l + side * short,
                    ];
                    b.poly(&clip(&stripe, &end), rgb(INK));
                    x += 20.0;
                }
            }
        }
        (Boulder, Stone) => {
            b.poly(&hull, line);
            b.poly(&inner, light);
            // A lump of somebody's house: broken faces, dots come from the shader, and rods.
            let away = mid + v2(half.x * 0.28, half.y * 0.32);
            b.poly(&clip_half(&inner, away, v2(-0.6, -0.8)), rgb(0x55504e));
            b.poly(
                &clip_half(&inner, mid - v2(half.x, half.y) * 0.45, v2(0.6, 0.8)),
                rgb(0xc9c5bb),
            );
            let ridge = [
                mid + v2(-0.42, -0.62) * half.x.min(half.y),
                mid + v2(0.06, -0.12) * half.x.min(half.y),
                mid + v2(0.62, -0.3) * half.x.min(half.y),
            ];
            b.polyline(&ridge, 3.0, line);
            b.line(ridge[1], mid + v2(-0.08, 0.66) * half.x.min(half.y), 3.0, line);
            for i in 0..3 {
                let a = 0.9 + i as f32 * 2.1 + hash(seed + i) * 0.6;
                let foot = mid + dir(a) * (half.x.min(half.y) * 0.66);
                let tip = mid + dir(a) * (half.x.min(half.y) * 0.9);
                b.line(foot, tip, 8.0, line);
                b.line(foot, tip, 4.0, rgb(RUST));
            }
            for i in 0..4 {
                let q =
                    mid + dir(hash(seed + i) * TAU) * (long * (0.25 + 0.4 * hash(seed + i * 5)));
                b.circle(q, 1.5 + long * 0.05 * hash(seed + i * 9), line);
            }
        }
        (_, stuff) => {
            let clear = stuff == Glass;
            b.poly(&hull, line);
            let ball = matches!(def.shape, Shape::Ball { .. });
            let down = |p: Vector2| ((p - mid).dot(v2(0.3, 0.95)) / half.y.max(1.0)) * 0.5 + 0.5;
            b.poly_with(&inner, |p| mix(light, dark, down(p)));
            match stuff {
                Glass | Ice => {
                    b.poly(
                        &inset(&inner, 3.5),
                        if clear { fade(rgb(0x3f94b3), 0.55) } else { light },
                    );
                    // slanted reflections
                    for (x, w) in [(-0.45, 0.16), (-0.05, 0.07), (0.5, 0.11)] {
                        let (x, w, lean) = (x * half.x, w * half.x.max(half.y), half.y * 0.7);
                        let y = half.y;
                        let bar = [
                            v2(x - w + lean, -y),
                            v2(x + w + lean, -y),
                            v2(x + w - lean, y),
                            v2(x - w - lean, y),
                        ];
                        b.poly(&clip(&bar.map(|p| p + mid), &inner), fade(Color::WHITE, 0.5));
                    }
                    if clear && stage > 0 {
                        // That will hold.
                        for s in [-1.0, 1.0] {
                            let d = v2(half.x, half.y * s) * 0.55;
                            let n = v2(-d.y, d.x).normalized_or_zero() * 5.0;
                            let tape = [mid - d - n, mid + d - n, mid + d + n, mid - d + n];
                            b.poly(&clip(&tape, &inner), fade(rgb(TAPE), 0.9));
                        }
                    }
                }
                Rubber if ball => {
                    // A tyre. Its tread is what bounces, and a painted line shows how it rolls.
                    let r = half.x;
                    let n = (r * 0.42).round().max(8.0) as i32;
                    for i in 0..n {
                        let d = dir(i as f32 * TAU / n as f32);
                        b.line(mid + d * (r - 1.0), mid + d * (r * 0.84), 4.0, line);
                    }
                    b.ring(mid, r * 0.74, 3.0, rgb(0x8d8883));
                    b.arc(mid, r * 0.74, r * 0.09, 0.3, 1.5, rgb(PAPER));
                    b.arc(mid, r * 0.74, r * 0.09, 3.4, 4.7, rgb(PAPER));
                    b.circle(mid, r * 0.52, line);
                    b.circle(mid, r * 0.46, rgb(0xb9b5ac));
                    for i in 0..5 {
                        let d = dir(i as f32 * TAU / 5.0);
                        b.circle(mid + d * r * 0.28, r * 0.085, line);
                    }
                    b.circle(mid, r * 0.12, line);
                }
                Metal if ball => {
                    b.ring(mid, half.x * 0.62, 3.0, fade(dark, 0.9));
                    for i in 0..8 {
                        b.circle(
                            mid + dir(i as f32 * TAU / 8.0) * half.x * 0.78,
                            2.8,
                            darker(dark, 0.3),
                        );
                    }
                    b.arc(
                        mid,
                        half.x * 0.42,
                        half.x * 0.14,
                        PI * 1.05,
                        PI * 1.5,
                        fade(Color::WHITE, 0.7),
                    );
                }
                _ => {
                    // framed panel with bolts, and a sheet that has begun to rust
                    b.poly(&inset(&inner, short * 0.24), line);
                    let panel = inset(&inner, short * 0.24 + 3.0);
                    b.poly(&panel, mix(light, dark, 0.45));
                    if panel.len() > 2 && stuff == Metal {
                        rust(&mut b, &panel, seed);
                    }
                    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                        let q = mid + v2(sx * (half.x - 10.0), sy * (half.y - 10.0));
                        if distance_to(&inner, q).0 < -3.0 {
                            b.circle(q, 2.8, line);
                        }
                    }
                }
            }
        }
    }

    // Damage: cracks from the edges inwards, then bites taken out.
    if stage > 0 {
        let brittle = matches!(def.material, Material::Glass | Material::Ice);
        let crack = if brittle { Color::WHITE } else { line };
        for i in 0..stage as u32 * 2 {
            let k = seed * 31 + i * 13;
            let a = hash(k) * TAU;
            let mut at = mid + v2(a.cos() * half.x, a.sin() * half.y) * 0.86;
            let mut heading = a + PI + hash(k + 1) - 0.5;
            let mut width = 4.5;
            for j in 0..3 {
                let next = at + dir(heading) * (short * (0.28 + 0.3 * hash(k + j)));
                if distance_to(&inner, next).0 > -2.0 {
                    break;
                }
                if distance_to(&inner, at).0 < -2.0 {
                    b.taper(at, next, width, width * 0.6, crack);
                }
                (at, width) = (next, width * 0.6);
                heading += (hash(k + j + 5) - 0.5) * 2.4;
            }
        }
        if stage >= 2 && !brittle {
            let soot =
                |p: Vector2| fade(Color::BLACK, 0.12 + 0.12 * ((p.y - mid.y) / half.y.max(1.0)));
            b.poly_with(&inner, soot);
        }
    }
    b
}

/// What crates are stencilled with; none of it helps.
fn crate_mark(b: &mut Brush, mid: Vector2, half: Vector2, frame: f32, seed: u32) {
    let r = (half.x.min(half.y) - frame * 2.0) * 0.72;
    if r < 8.0 {
        return;
    }
    let ink = fade(rgb(INK), 0.82);
    match seed % 4 {
        // This way up, whichever way that is by now.
        0 => {
            for x in [-0.45, 0.45] {
                let at = |dx: f32, y: f32| mid + v2(x + dx, y) * r;
                b.line(at(0.0, 0.6), at(0.0, -0.3), r * 0.2, ink);
                b.poly(&[at(-0.36, -0.2), at(0.0, -0.8), at(0.36, -0.2)], ink);
            }
            b.line(mid + v2(-0.9, 0.9) * r, mid + v2(0.9, 0.9) * r, r * 0.18, ink);
        }
        // Somebody disagreed with the contents.
        1 => doodle(b, mid, r * 0.72, 0.0, rgb(DANGER), seed),
        2 => doodle(b, mid, r * 0.62, 5.0, ink, seed),
        _ => {}
    }
}

/// Patches of rust with a paler rim, inside `area`.
fn rust(b: &mut Brush, area: &[Vector2], seed: u32) {
    let (mid, half) = bounds(area);
    for i in 0..3u32 {
        let r = |k: u32| hash(seed.wrapping_mul(29).wrapping_add(i * 11 + k));
        let at = mid + v2((r(0) * 2.0 - 1.0) * half.x, (r(1) * 2.0 - 1.0) * half.y);
        let size = half.x.min(half.y) * (0.22 + 0.3 * r(2));
        for (k, c) in [(1.0, 0x9a4a22), (0.62, 0x5e2d17)] {
            // Convex, as it gets clipped.
            let patch: Vec<_> = (0..7)
                .map(|j| at + dir(j as f32 * TAU / 7.0) * size * k * (0.9 + 0.1 * r(j + 3)))
                .collect();
            b.poly(&clip(&patch, area), rgb(c));
        }
    }
}

fn joints(view: &View, frame: &Frame, b: &mut Brush) {
    let (ink, steel) = (rgb(INK), rgb(STEEL));
    let locate = |body: BodyRef, local: Vec2| match body {
        BodyRef::World => Some((px(local), 0.0)),
        BodyRef::Prop(i) => {
            let p = frame.props.iter().find(|p| p.state.id == i)?;
            Some((px(p.pos + local.rotated(p.rot)), p.rot))
        }
    };
    let is = |body: BodyRef, kind: PropKind| match body {
        BodyRef::World => false,
        BodyRef::Prop(i) => view.prop_defs.get(&i).is_some_and(|d| d.kind == kind),
    };
    for j in &view.map.def.joints {
        let (Some((a, _)), Some((z, rot))) = (locate(j.a, j.anchor_a), locate(j.b, j.anchor_b))
        else {
            continue;
        };
        match j.kind {
            JointKind::Rope { length } => rope(b, a, z, length * PIXELS_PER_METRE),
            JointKind::Hinge { motor: Some(_), .. } => {
                // hub with bolts that turn
                b.circle(a, 23.0, ink);
                b.circle(a, 19.0, rgb(0x6c6761));
                b.arc(a, 15.0, 4.0, PI, PI * 1.6, fade(Color::WHITE, 0.35));
                for i in 0..5 {
                    b.circle(a + dir(rot + i as f32 * TAU / 5.0) * 12.0, 2.8, ink);
                }
                b.circle(a, 6.0, rgb(YELLOW));
            }
            // A weld in the middle of a windmill would cover its hub.
            JointKind::Weld if is(j.b, PropKind::Spinner) => {}
            // Links overlap; their joints need no decoration unless they are mounted on a wall.
            JointKind::Hinge { .. } if is(j.b, PropKind::ChainLink) && j.a != BodyRef::World => {}
            // between the planks of a bridge
            JointKind::Hinge { .. } if j.a != BodyRef::World => {
                b.circle(a, 7.0, ink);
                b.circle(a, 4.0, steel);
            }
            JointKind::Hinge { .. } => {
                b.circle(a, 11.0, ink);
                b.circle(a, 7.5, steel);
                let slot = dir(rot + 0.6) * 5.0;
                b.line(a - slot, a + slot, 2.6, ink);
            }
            JointKind::Weld => {
                let xf = Xf::new((a + z) * 0.5, rot);
                b.poly(&xf.all(&rect_points(v2(0.0, 0.0), v2(10.0, 10.0))), ink);
                b.poly(&xf.all(&rect_points(v2(0.0, 0.0), v2(7.0, 7.0))), rgb(0x8f8a83));
                b.circle(xf.origin(), 3.0, ink);
            }
        }
        if matches!(j.kind, JointKind::Rope { .. }) {
            for end in [a, z] {
                b.circle(end, 8.0, ink);
                b.circle(end, 5.0, steel);
            }
        }
    }
}

/// Twisted rope that sags when it is not taut.
fn rope(b: &mut Brush, a: Vector2, z: Vector2, length: f32) {
    let span = (z - a).length();
    let slack = (length * length - span * span).max(0.0).sqrt() * 0.42;
    let mid = (a + z) * 0.5 + v2(0.0, slack);
    let control = mid * 2.0 - (a + z) * 0.5;
    let n = (length.max(span) / 11.0).clamp(4.0, 60.0) as usize;
    let at = |i: usize| {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        a * (u * u) + control * (2.0 * u * t) + z * (t * t)
    };
    let pts: Vec<_> = (0..=n).map(at).collect();
    b.polyline(&pts, 10.0, rgb(INK));
    for (i, w) in pts.windows(2).enumerate() {
        b.line(w[0], w[1], 5.5, if i % 2 == 0 { rgb(0xd8c79a) } else { rgb(0x8f7448) });
    }
}
