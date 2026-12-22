//! Dynamic props and the joints between them.

use super::brush::*;
use super::terrain::shade;
use super::theme::*;
use crate::view::{Frame, PropView, View};
use godot::builtin::{Color, Vector2};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use tumblefire_core::Vec2;
use tumblefire_core::protocol::*;

const LINE: f32 = 4.0;
const SHADOW: Vector2 = v2(8.0, 11.0);

/// Main colours of a kind, for debris too.
pub fn material(kind: PropKind) -> [Color; 2] {
    match kind {
        PropKind::Crate | PropKind::Plank => [rgb(WOOD), rgb(0x9a6538)],
        PropKind::Barrel => [rgb(0x7f93b8), rgb(0x55658a)],
        PropKind::ExplosiveBarrel => [rgb(0xe2473d), rgb(0xa52a2c)],
        PropKind::ChainLink => [rgb(STEEL), rgb(0x6d7890)],
        PropKind::Spinner => [rgb(0xf2b632), rgb(0xb97f1c)],
        PropKind::Boulder => [rgb(0x9c9088), rgb(0x6d625e)],
    }
}
pub fn is_wood(kind: PropKind) -> bool {
    matches!(kind, PropKind::Crate | PropKind::Plank)
}

struct Sprite {
    /// How broken the mesh looks, 0..=3.
    stage: u8,
    mesh: Brush,
    outline: Vec<Vector2>,
    /// 1 right after being hit.
    flash: f32,
    hp: f32,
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
                };
                self.sprites.insert(p.state.id, sprite);
            }
            let s = self.sprites.get_mut(&p.state.id).expect("just added");
            s.hp = hp;
            s.flash = (s.flash - dt * 7.0).max(0.0);
        }
    }

    pub fn paint(
        &self,
        view: &View,
        frame: &Frame,
        shadow: &mut Brush,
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
            b.append_tinted(&s.mesh, xf, tint.0, tint.1);
        }
        joints(view, frame, b);
    }
}

fn paint(def: &PropDef, line: Color, stage: u8, seed: u32) -> Brush {
    let mut b = Brush::default();
    let raw = outline(&def.shape);
    let hull = soft_outline(&def.shape, 5.0);
    let inner = inset(&hull, LINE);
    let (mid, half) = bounds(&raw);
    let [light, dark] = material(def.kind);
    let rect = |x: f32, y: f32, w: f32, h: f32| rect_points(mid + v2(x, y), v2(w, h));
    let wide = half.x >= half.y;
    // Unit vector and length of the long side, for elongated things.
    let (u, long, short) =
        if wide { (v2(1.0, 0.0), half.x, half.y) } else { (v2(0.0, 1.0), half.y, half.x) };
    let side = v2(-u.y, u.x);

    match def.kind {
        PropKind::ChainLink => {
            // Oval ring; the hole shows what is behind.
            let w = short.max(6.0);
            let ring: Vec<_> = (0..=20)
                .map(|i| {
                    let d = dir(i as f32 * TAU / 20.0);
                    mid + u * d.x * (long - w * 0.2).max(w) + side * d.y * w * 0.8
                })
                .collect();
            b.polyline(&ring, w * 0.75 + 5.0, line);
            b.polyline(&ring, w * 0.75, dark);
            b.polyline(&ring, w * 0.3, light);
            return b;
        }
        PropKind::Crate => {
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
                    b.circle(q, 2.6, darker(dark, 0.35));
                }
            }
        }
        PropKind::Plank => {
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
                b.circle(mid + u * s * (long - 12.0), (short * 0.3).min(3.2), darker(dark, 0.4));
            }
        }
        PropKind::Barrel | PropKind::ExplosiveBarrel => {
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
                b.poly(&band, rgb(0xffcf3f));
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
                b.circle(c, s, rgb(0xfff3d0));
                let flame = [
                    v2(0.0, -0.8),
                    v2(0.42, -0.1),
                    v2(0.4, 0.4),
                    v2(0.0, 0.65),
                    v2(-0.4, 0.4),
                    v2(-0.3, -0.2),
                ];
                b.poly(&xf.scale(s, s).all(&flame), rgb(0xe2473d));
                b.oval(&xf, v2(0.0, s * 0.3), v2(s * 0.18, s * 0.26), rgb(0xffcf3f));
            }
            let rib = darker(dark, 0.15);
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
                    let bar = bar.map(|p| p - u * 2.6);
                    b.poly(&clip(&bar, &inner), fade(Color::WHITE, 0.2));
                }
            }
        }
        PropKind::Spinner => {
            b.poly(&hull, line);
            b.poly(&inner, rgb(0x6d7890));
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
        PropKind::Boulder => {
            b.poly(&hull, line);
            b.poly(&inner, light);
            // shaded side and craters
            let away = mid + v2(half.x * 0.28, half.y * 0.32);
            b.poly(&clip_half(&inner, away, v2(-0.6, -0.8)), dark);
            b.poly(
                &clip_half(&inner, mid - v2(half.x, half.y) * 0.5, v2(0.6, 0.8)),
                lighter(light, 0.18),
            );
            for i in 0..5 {
                let q = mid + dir(hash(seed + i) * TAU) * (long * (0.2 + 0.5 * hash(seed + i * 5)));
                let r = long * (0.07 + 0.1 * hash(seed + i * 9));
                b.circle(q, r, darker(dark, 0.12));
                b.circle(q + v2(1.5, 2.0), r * 0.75, mix(light, dark, 0.5));
            }
        }
    }

    // Damage: cracks from the edges inwards, then bites taken out.
    if stage > 0 {
        let crack = darker(dark, 0.6);
        for i in 0..stage as u32 * 2 {
            let k = seed * 31 + i * 13;
            let a = hash(k) * TAU;
            let mut at = mid + v2(a.cos() * half.x, a.sin() * half.y) * 0.98;
            let mut heading = a + PI + hash(k + 1) - 0.5;
            let mut width = 4.5;
            for j in 0..3 {
                let next = at + dir(heading) * (short * (0.28 + 0.3 * hash(k + j)));
                if distance_to(&inner, next).0 > -2.0 {
                    break;
                }
                if distance_to(&hull, at).0 < 0.0 {
                    b.taper(at, next, width, width * 0.6, crack);
                }
                (at, width) = (next, width * 0.6);
                heading += (hash(k + j + 5) - 0.5) * 2.4;
            }
        }
        if stage >= 2 {
            let soot =
                |p: Vector2| fade(Color::BLACK, 0.12 + 0.12 * ((p.y - mid.y) / half.y.max(1.0)));
            b.poly_with(&inner, soot);
        }
    }
    b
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
    let link = |body: BodyRef| match body {
        BodyRef::World => false,
        BodyRef::Prop(i) => view.prop_defs.get(&i).is_some_and(|d| d.kind == PropKind::ChainLink),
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
                b.circle(a, 19.0, rgb(0x5a6478));
                b.arc(a, 15.0, 4.0, PI, PI * 1.6, fade(Color::WHITE, 0.35));
                for i in 0..5 {
                    b.circle(a + dir(rot + i as f32 * TAU / 5.0) * 12.0, 2.8, ink);
                }
                b.circle(a, 6.0, rgb(0xf2b632));
            }
            // Links overlap; their joints need no decoration unless they are mounted on a wall.
            JointKind::Hinge { .. } if link(j.b) && j.a != BodyRef::World => {}
            JointKind::Hinge { .. } => {
                b.circle(a, 11.0, ink);
                b.circle(a, 7.5, steel);
                let slot = dir(rot + 0.6) * 5.0;
                b.line(a - slot, a + slot, 2.6, rgb(0x4a5166));
            }
            JointKind::Weld => {
                let xf = Xf::new((a + z) * 0.5, rot);
                b.poly(&xf.all(&rect_points(v2(0.0, 0.0), v2(10.0, 10.0))), ink);
                b.poly(&xf.all(&rect_points(v2(0.0, 0.0), v2(7.0, 7.0))), rgb(0x6d7890));
                b.circle(xf.origin(), 3.0, steel);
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
        b.line(w[0], w[1], 5.5, if i % 2 == 0 { rgb(0xe0c48f) } else { rgb(0xb58f58) });
    }
}
