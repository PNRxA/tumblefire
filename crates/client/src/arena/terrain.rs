//! The immovable part of a map: platforms (including scripted ones), hazards, bounce pads and the
//! edges one can fall off.

use super::brush::*;
use super::elements;
use super::theme::{DANGER, FIRE, INK, Palette, STEEL, palette};
use godot::builtin::{Color, Vector2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tumblefire_core::Vec2;
use tumblefire_core::protocol::*;

const LINE: f32 = 4.0;
const SHADOW: Vector2 = v2(9.0, 13.0);

/// One [`StaticDef`].
pub struct Piece {
    /// Collision outline in local pixels.
    outline: Vec<Vector2>,
    reach: f32,
    mesh: Brush,
    pos: Vec2,
    rot: f32,
    motion: Option<MotionDef>,
    belt: f32,
    crumble: Option<CrumbleDef>,
    brick: Option<BrickDef>,
    /// Share of health left, for what can be broken.
    health: f32,
    /// Button that moves it, and how.
    door: Option<(usize, DoorDef)>,
    /// Not there at the moment.
    gone: bool,
    /// Seconds until it falls, or comes back.
    left: Option<f32>,
    pub xf: Xf,
}

struct Hazard {
    def: HazardDef,
    outline: Vec<Vector2>,
    xf: Xf,
}

struct Pad {
    /// Origin in the middle of the box, -y pointing at the launching face.
    xf: Xf,
    half: Vector2,
    since_used: f32,
}

pub struct Terrain {
    pub palette: Palette,
    pub pieces: Vec<Piece>,
    hazards: Vec<Hazard>,
    pads: Vec<Pad>,
    plates: Vec<PlateDef>,
    /// Arena half extents in pixels.
    pub half: Vector2,
    /// Stretches of the bottom edge with nothing to stand on: from, to.
    pits: Vec<(f32, f32)>,
}

impl Terrain {
    pub fn new(map: &MapDef) -> Self {
        let palette = palette(map.theme);
        let mut pieces: Vec<Piece> = map
            .statics
            .iter()
            .enumerate()
            .map(|(i, s)| Piece {
                outline: outline(&s.shape),
                reach: outline(&s.shape).iter().map(|p| p.length()).fold(0.0, f32::max),
                mesh: if s.crumble.is_some() {
                    let cloud = map.theme == Theme::Cloudtop;
                    elements::crumbling(&outline(&s.shape), cloud, &palette, i as u32 * 77)
                } else if s.brick.is_some() {
                    elements::brick(&outline(&s.shape), map.theme, &palette, i as u32 * 77)
                } else {
                    platform(s, map.theme, &palette, i as u32)
                },
                pos: s.pos,
                rot: s.rot,
                motion: s.motion,
                belt: s.belt,
                crumble: s.crumble,
                brick: s.brick,
                health: 1.0,
                door: map.plates.iter().enumerate().find_map(|(k, plate)| {
                    let door = plate.doors.iter().find(|d| d.piece as usize == i)?;
                    Some((k, door.clone()))
                }),
                gone: false,
                left: None,
                xf: Xf::new(px(s.pos), s.rot),
            })
            .collect();
        pieces.iter_mut().for_each(|p| p.outline = inset(&p.outline, 0.0));
        let hazards = map
            .hazards
            .iter()
            .map(|h| Hazard {
                def: h.clone(),
                outline: soft_outline(&h.shape, 6.0),
                xf: Xf::new(px(h.pos), h.rot),
            })
            .collect();
        let half = px(map.half_size);
        let mut terrain = Self {
            palette,
            pieces,
            hazards,
            pads: map.bounce_pads.iter().map(pad).collect(),
            plates: map.plates.clone(),
            half,
            pits: vec![],
        };
        terrain.pits = terrain.find_pits();
        terrain
    }

    fn find_pits(&self) -> Vec<(f32, f32)> {
        const STEP: f32 = 12.0;
        let mut pits: Vec<(f32, f32)> = vec![];
        let mut x = -self.half.x + STEP / 2.0;
        while x < self.half.x {
            let covered = (0..8).any(|k| {
                let p = v2(x, self.half.y - 6.0 - k as f32 * 24.0);
                self.pieces.iter().any(|s| s.still() && s.distance(p).0 < 4.0)
                    || self.hazards.iter().any(|h| {
                        let local = Xf::new(v2(0.0, 0.0), -h.def.rot).p(p - px(h.def.pos));
                        distance_to(&h.outline, local).0 < 4.0
                    })
            });
            if !covered {
                match pits.last_mut() {
                    Some(last) if x - last.1 < STEP => last.1 = x + STEP / 2.0,
                    _ => pits.push((x - STEP / 2.0, x + STEP / 2.0)),
                }
            }
            x += STEP;
        }
        pits.retain(|p| p.1 - p.0 > 40.0);
        pits
    }

    /// `t` is the map's motion clock.
    pub fn update(
        &mut self,
        t: f32,
        crumbles: &[CrumbleState],
        plates: &[PlateState],
        bricks: &[BrickState],
        dt: f32,
    ) {
        for (i, p) in self.pieces.iter_mut().enumerate() {
            if let Some(def) = p.brick {
                let state = bricks.iter().find(|b| b.index as usize == i);
                p.health = state.map_or(1.0, |s| s.hp.get());
                p.gone = p.health <= 0.0;
                let left = state.map(|s| s.ticks as f32 * tumblefire_core::DT);
                p.left = left.filter(|_| p.gone && def.back > 0.0);
            }
            if let Some((k, door)) = &p.door {
                let open = plates.iter().find(|s| s.index as usize == *k);
                let open = open.map_or(0.0, |s| s.open as f32);
                p.xf = Xf::new(px(p.pos + self.plates[*k].shift(door, open)), p.rot);
            }
        }
        for (i, p) in self.pieces.iter_mut().enumerate().filter(|(_, p)| p.crumble.is_some()) {
            let state = crumbles.iter().find(|c| c.index as usize == i);
            p.gone = state.is_some_and(|s| s.gone);
            p.left = state.map(|s| s.ticks as f32 * tumblefire_core::DT);
        }
        for p in &mut self.pieces {
            if let Some(m) = p.motion {
                let (pos, rot) = m.pose(p.pos, p.rot, t);
                p.xf = Xf::new(px(pos), rot);
            }
        }
        for h in &mut self.hazards {
            if let Some(m) = h.def.motion {
                let (pos, rot) = m.pose(h.def.pos, h.def.rot, t);
                h.xf = Xf::new(px(pos), rot);
            }
        }
        self.pads.iter_mut().for_each(|p| p.since_used += dt);
    }

    /// Terrain piece containing a point, the closest point on its surface, and the normal there.
    pub fn solid(&self, p: Vector2) -> Option<(usize, Vector2, Vector2)> {
        self.pieces.iter().enumerate().find_map(|(i, s)| {
            let (d, normal) = s.distance(p);
            (d < 0.0 && !s.gone).then_some((i, p - normal * d, normal))
        })
    }

    /// Outlines of the platforms that never move.
    pub fn still(&self) -> impl Iterator<Item = Vec<Vector2>> {
        self.pieces.iter().filter(|p| p.still()).map(|p| p.xf.all(&p.outline))
    }

    /// Pieces within `reach`: index, closest surface point, its normal, and distance.
    pub fn near(&self, p: Vector2, reach: f32) -> Vec<(usize, Vector2, Vector2, f32)> {
        let pieces = self.pieces.iter().enumerate();
        pieces
            .filter_map(|(i, s)| {
                let (d, normal) = s.distance(p);
                (d < reach && !s.gone).then(|| (i, p - normal * d, normal, d.max(0.0)))
            })
            .collect()
    }

    /// Where something outside crossed the arena's edge, and the direction back in.
    pub fn exit(&self, p: Vector2) -> (Vector2, Vector2) {
        let over = v2(p.x.abs() - self.half.x, p.y.abs() - self.half.y);
        let edge = v2(p.x.clamp(-self.half.x, self.half.x), p.y.clamp(-self.half.y, self.half.y));
        let inward = if over.x > over.y { v2(-p.x.signum(), 0.0) } else { v2(0.0, -p.y.signum()) };
        (edge, inward)
    }

    pub fn pad_used(&mut self, pad: usize) -> Option<(Vector2, Vector2)> {
        let p = self.pads.get_mut(pad)?;
        p.since_used = 0.0;
        Some((p.xf.p(v2(0.0, -p.half.y)), p.xf.vec(v2(0.0, -1.0))))
    }

    /// Random spots on lava surfaces, for embers. `pick` returns numbers in 0..1.
    pub fn lava_spots(&self, mut pick: impl FnMut() -> f32) -> Vec<Vector2> {
        let lava = self.hazards.iter().filter(|h| h.def.kind == HazardKind::Lava);
        lava.filter_map(|h| {
            let (mid, half) = bounds(&h.outline);
            let at = v2(mid.x + (pick() * 2.0 - 1.0) * half.x, mid.y - half.y * pick());
            // Wider pools emit more.
            (pick() < half.x / 500.0 && distance_to(&h.outline, at).0 < 0.0).then(|| h.xf.p(at))
        })
        .collect()
    }
    pub fn has_lava(&self) -> bool {
        self.hazards.iter().any(|h| h.def.kind == HazardKind::Lava)
    }

    // ---------------------------------------------------------------- painting

    /// Everything that keeps still; needs to be painted only once.
    pub fn paint_static(&self, shadow: &mut Brush, b: &mut Brush) {
        for p in &self.pieces {
            if p.motion.is_some() {
                self.paint_rail(p, shadow);
            } else if let Some((k, door)) = &p.door {
                self.paint_wire(*k, p, door, shadow);
            } else if p.still() {
                p.paint(shadow, b);
            }
        }
        // saws on tracks
        for h in self.hazards.iter().filter(|h| h.def.kind == HazardKind::Saw) {
            if let Some(m) = h.def.motion {
                self.paint_track(px(h.def.pos), px(h.def.pos + m.offset), shadow);
            }
        }
    }
    pub fn paint_moving(&self, shadow: &mut Brush, b: &mut Brush, t: f32) {
        for p in &self.pieces {
            if p.crumble.is_some() {
                p.paint_crumbling(shadow, b, self.palette.cap_light, t);
            } else if p.brick.is_some() {
                p.paint_brick(shadow, b, &self.palette);
            } else if p.motion.is_some() {
                p.paint(shadow, b);
            } else if let Some((k, _)) = &p.door {
                p.paint(shadow, b);
                // The same lamp as on its button.
                let at = p.xf.origin();
                b.circle(at, 9.0, self.palette.line);
                b.circle(at, 6.0, elements::plate_color(*k));
            }
            if p.belt != 0.0 {
                elements::paint_belt(b, &p.outline, &p.xf, p.belt, self.palette.line, t);
            }
        }
    }

    /// Shows which button moves what, and where to.
    fn paint_wire(&self, k: usize, p: &Piece, door: &DoorDef, b: &mut Brush) {
        let c = fade(elements::plate_color(k), 0.4);
        let (from, shut) = (px(self.plates[k].pos), px(p.pos));
        // Along the walls, as electricians like it.
        let corner = v2(shut.x, from.y);
        for (a, z) in [(from, corner), (corner, shut)] {
            let n = ((z - a).length() / 20.0) as i32;
            for i in 0..n {
                b.circle(a + (z - a) * (i as f32 / n as f32), 2.5, c);
            }
        }
        let open = Xf::new(px(p.pos + door.offset), p.rot).all(&inset(&p.outline, 3.0));
        for (i, &a) in open.iter().enumerate() {
            let z = open[(i + 1) % open.len()];
            let n = ((z - a).length() / 24.0).ceil().max(1.0) as i32;
            for j in 0..n {
                b.circle(a + (z - a) * (j as f32 / n as f32), 2.0, c);
            }
        }
    }

    fn paint_rail(&self, p: &Piece, b: &mut Brush) {
        if let Some(m) = p.motion {
            self.paint_track(px(p.pos), px(p.pos + m.offset), b);
        }
    }
    /// Dotted path that something travels along.
    fn paint_track(&self, from: Vector2, to: Vector2, b: &mut Brush) {
        let len = (to - from).length();
        if len < 10.0 {
            return;
        }
        let c = fade(self.palette.cap_light, 0.28);
        let n = (len / 22.0) as i32;
        for i in 0..=n {
            b.circle(from + (to - from) * (i as f32 / n as f32), 3.0, c);
        }
        for end in [from, to] {
            b.ring(end, 9.0, 3.0, c);
        }
    }

    pub fn paint_hazards(&self, b: &mut Brush, glow: &mut Brush, t: f32) {
        for h in &self.hazards {
            match h.def.kind {
                HazardKind::Lava => lava(b, glow, h, t),
                HazardKind::Saw => saw(b, h, t),
                HazardKind::Spikes => spikes(b, h),
            }
        }
    }

    pub fn paint_pads(&self, shadow: &mut Brush, b: &mut Brush, glow: &mut Brush, t: f32) {
        for p in &self.pads {
            let s = p.since_used;
            // The plate shoots up and wobbles back.
            let lift = if s < 1.2 { (-s * 4.5).exp() * (s * 21.0).cos() * 24.0 } else { 0.0 };
            let (w, h) = (p.half.x, p.half.y);
            let accent = rgb(0x2ee6c0);
            let foot = rect_points(v2(0.0, h - 5.0), v2(w, 5.0));
            let plate_y = -h + 6.0 - lift;
            let plate = rounded(&rect_points(v2(0.0, plate_y), v2(w, 8.0)), 6.0);
            shadow.poly(&p.xf.all(&plate).iter().map(|&q| q + SHADOW).collect::<Vec<_>>(), shade());
            b.poly(&p.xf.all(&inset(&foot, -LINE)), self.palette.line);
            b.poly(&p.xf.all(&foot), rgb(0x5a6478));
            // coil
            let coils = 5;
            let top = plate_y + 6.0;
            let y = |i: i32| top + (h - 8.0 - top) * i as f32 / coils as f32;
            for k in [-0.55, 0.55] {
                for i in 0..coils {
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let (a, c) =
                        (v2(w * k - side * w * 0.2, y(i)), v2(w * k + side * w * 0.2, y(i + 1)));
                    b.line(p.xf.p(a), p.xf.p(c), 8.0, self.palette.line);
                    b.line(p.xf.p(a), p.xf.p(c), 4.0, rgb(STEEL));
                }
            }
            b.poly(&p.xf.all(&inset(&plate, -LINE)), self.palette.line);
            b.poly(&p.xf.all(&plate), accent);
            let shine = rect_points(v2(0.0, plate_y - 4.0), v2(w - 7.0, 2.0));
            b.poly(&p.xf.all(&shine), lighter(accent, 0.65));
            // chevrons floating off in the launch direction
            for i in 0..2 {
                let k = (t * 0.9 + i as f32 * 0.5).fract();
                let y = -h - 12.0 - k * 34.0;
                let c = fade(accent, (1.0 - k) * (k * 6.0).min(1.0) * 0.8);
                let tip = p.xf.p(v2(0.0, y - 8.0));
                b.line(p.xf.p(v2(-12.0, y)), tip, 5.0, c);
                b.line(p.xf.p(v2(12.0, y)), tip, 5.0, c);
            }
            glow.glow(p.xf.p(v2(0.0, -h)), w * 1.5, fade(accent, 0.16 + 0.6 * (-s * 5.0).exp()));
        }
    }

    /// Warns about edges one can fall off.
    pub fn paint_pits(&self, b: &mut Brush, t: f32) {
        let danger = rgb(DANGER);
        let bottom = self.half.y + 40.0;
        for &(l, r) in &self.pits {
            let (deep, clear) = (fade(danger, 0.5), fade(danger, 0.0));
            let pulse = 78.0 + 12.0 * (t * 2.2).sin();
            // Ends inside the arena taper off, except behind the walls that cause them.
            let soft = 26.0;
            let top = bottom - 40.0 - pulse;
            for (x0, x1, c0, c1) in
                [(l - soft, l, clear, deep), (l, r, deep, deep), (r, r + soft, deep, clear)]
            {
                b.gradient_quad(
                    [v2(x0, top), v2(x1, top), v2(x1, bottom), v2(x0, bottom)],
                    [clear, clear, c1, c0],
                );
            }
            let n = ((r - l) / 74.0).max(1.0) as i32;
            for i in 0..n {
                let x = l + (r - l) * (i as f32 + 0.5) / n as f32;
                let k = (t * 0.55 + hash(i as u32) * 0.35).fract();
                let y = self.half.y - 52.0 + k * 42.0;
                let c = fade(lighter(danger, 0.35), 0.75 * (k * PI).sin());
                b.line(v2(x - 11.0, y - 8.0), v2(x, y), 5.0, c);
                b.line(v2(x + 11.0, y - 8.0), v2(x, y), 5.0, c);
            }
        }
    }
}

impl Piece {
    fn distance(&self, p: Vector2) -> (f32, Vector2) {
        let d = p - self.xf.origin();
        let gap = d.length() - self.reach;
        if gap > 8.0 {
            return (gap, v2(0.0, -1.0));
        }
        let (dist, n) = distance_to(&self.outline, self.to_local(p));
        (dist, self.xf.vec(n))
    }
    /// Assumes that the transform is a rotation and translation.
    pub fn to_local(&self, p: Vector2) -> Vector2 {
        let d = p - self.xf.origin();
        v2(d.dot(self.xf.vec(v2(1.0, 0.0))), d.dot(self.xf.vec(v2(0.0, 1.0))))
    }
    pub fn local_outline(&self) -> &[Vector2] {
        &self.outline
    }
    /// Always in the same place, and always there.
    fn still(&self) -> bool {
        self.motion.is_none()
            && self.crumble.is_none()
            && self.brick.is_none()
            && self.door.is_none()
    }
    /// Cracks more and more, and leaves a dotted outline if it will be back.
    fn paint_brick(&self, shadow: &mut Brush, b: &mut Brush, p: &Palette) {
        if self.gone {
            if let (Some(left), Some(def)) = (self.left, self.brick) {
                self.paint_outline(b, p.cap_light, 1.0 - left / def.back);
            }
            return;
        }
        self.paint(shadow, b);
        let (mid, half) = bounds(&self.outline);
        let hurt = 1.0 - self.health;
        let seed = (self.pos.x * 31.0 + self.pos.y * 17.0).to_bits();
        for i in 0..(hurt * 7.0).ceil() as u32 {
            // From somewhere at the edge towards the middle, in zigzag.
            let a = hash(seed ^ i) * TAU;
            let from = mid + v2(a.cos() * half.x, a.sin() * half.y) * 0.95;
            let to = mid + v2(hash(seed ^ (i + 50)) - 0.5, hash(seed ^ (i + 70)) - 0.5) * half;
            let across = v2(-(to - from).y, (to - from).x) * 0.18;
            let path =
                [from, from + (to - from) * 0.35 + across, from + (to - from) * 0.7 - across, to];
            b.polyline(&self.xf.all(&path), 2.5 + 2.0 * hurt, p.line);
        }
    }
    /// Dots that get bigger towards the time when it is back, `k` = 1.
    fn paint_outline(&self, b: &mut Brush, line: Color, k: f32) {
        let k = k.clamp(0.0, 1.0);
        let world = self.xf.all(&inset(&self.outline, 3.0));
        for (i, &a) in world.iter().enumerate() {
            let z = world[(i + 1) % world.len()];
            let n = ((z - a).length() / 16.0).ceil().max(1.0) as i32;
            for j in 0..n {
                let at = a + (z - a) * (j as f32 / n as f32);
                b.circle(at, 1.5 + 2.5 * k * k, fade(line, 0.25 + 0.45 * k * k));
            }
        }
    }
    /// Shakes before it goes, and leaves a dotted outline that fills up until it is back.
    fn paint_crumbling(&self, shadow: &mut Brush, b: &mut Brush, line: Color, t: f32) {
        let Some(def) = self.crumble else { return };
        if self.gone {
            return self.paint_outline(b, line, 1.0 - self.left.unwrap_or(0.0) / def.gone.max(0.1));
        }
        let Some(left) = self.left else { return self.paint(shadow, b) };
        let k = 1.0 - (left / def.delay.max(0.1)).clamp(0.0, 1.0);
        let shake = v2((t * 71.0).sin(), (t * 93.0).cos()) * (1.0 + 3.5 * k);
        let xf = self.xf.moved(shake + v2(0.0, 4.0 * k));
        let cast: Vec<_> = self.outline.iter().map(|&p| xf.p(p) + SHADOW).collect();
        shadow.poly(&cast, shade());
        let heat = k * (0.35 + 0.25 * (t * 30.0).sin());
        b.append_tinted(&self.mesh, xf, rgb(0xff7a4a), heat);
    }
    fn paint(&self, shadow: &mut Brush, b: &mut Brush) {
        let world: Vec<_> = self.outline.iter().map(|&p| self.xf.p(p) + SHADOW).collect();
        shadow.poly(&world, shade());
        b.append(&self.mesh, self.xf);
    }
}

pub fn shade() -> Color {
    Color::from_rgba(0.02, 0.01, 0.06, 0.32)
}

// ---------------------------------------------------------------- platforms

/// A platform in local coordinates. `rot` of the definition decides which edges are on top.
fn platform(s: &StaticDef, theme: Theme, p: &Palette, seed: u32) -> Brush {
    let mut b = Brush::default();
    let raw = outline(&s.shape);
    let ball = matches!(s.shape, Shape::Ball { .. });
    let corner = if ball { 0.0 } else { 9.0 };
    let hull = rounded(&raw, corner);
    let inner = rounded(&inset(&raw, LINE), corner - 3.0);
    if inner.len() < 3 {
        return b;
    }
    let world = Xf::new(v2(0.0, 0.0), s.rot);
    let (mid, half) = bounds(&world.all(&raw));
    let down = |q: Vector2| ((world.p(q).y - mid.y) / half.y.max(1.0) * 0.5 + 0.5).clamp(0.0, 1.0);

    if s.one_way {
        one_way(&mut b, &world, &hull, &inner, p);
        return b;
    }

    let (mut body, mut cap, mut cap_light) = (p.body, p.cap, p.cap_light);
    match s.surface {
        Surface::Normal => {}
        Surface::Ice => {
            body = [rgb(0x8fd0ea), rgb(0x4f93bb)];
            (cap, cap_light) = (rgb(0xd6f6ff), Color::WHITE);
        }
        Surface::Rubber => {
            body = [rgb(0xb8478a), rgb(0x7c2f6b)];
            (cap, cap_light) = (rgb(0xff7dbd), rgb(0xffc4e2));
        }
    }

    if theme == Theme::Glacier && s.motion.is_none() {
        icicles(&mut b, &world, &raw, p, seed);
    }
    b.poly(&hull, p.line);
    b.poly_with(&inner, |q| mix(body[0], body[1], down(q)));
    details(&mut b, s, theme, p, body, &inner, seed);

    // Covering on every edge that faces up.
    let n = raw.len();
    let sign = if area(&raw) > 0.0 { 1.0 } else { -1.0 };
    for i in 0..n {
        let (a, c) = (raw[i], raw[(i + 1) % n]);
        let along = c - a;
        let len = along.length();
        if len < 1.0 {
            continue;
        }
        let u = along / len;
        let normal = v2(u.y, -u.x) * sign;
        let up = world.vec(normal).y < -0.6;
        if !up && theme != Theme::Neon {
            continue;
        }
        // Extent of the piece below this edge.
        let deep = raw.iter().map(|&p| (a - p).dot(normal)).fold(0.0, f32::max);
        let thick = (deep * 0.4).clamp(5.0, 13.0);
        let strip = |depth: f32| clip_half(&inner, a - normal * depth, -normal);
        if theme == Theme::Neon && s.surface == Surface::Normal {
            // Glowing trim all around instead.
            b.poly(&strip(LINE + 3.0), if up { p.cap } else { fade(p.accent, 0.65) });
            if up {
                b.poly(&strip(LINE + 11.0), fade(p.cap, 0.25));
            }
            continue;
        }
        b.poly(&strip(LINE + thick), cap);
        if !matches!(theme, Theme::Foundry | Theme::Orbit | Theme::Carnival | Theme::Playroom)
            && !ball
            && deep > 40.0
        {
            // scalloped lower edge
            let count = (len / 27.0) as i32;
            for k in 0..count {
                let x = (k as f32 + 0.5) / count as f32;
                let r = 6.0 + 5.0 * hash(seed * 97 + i as u32 * 31 + k as u32);
                if len * x > r + 8.0 && len * (1.0 - x) > r + 8.0 {
                    b.circle(a + along * x - normal * (LINE + thick - 1.0), r, cap);
                }
            }
        }
        b.poly(&strip(LINE + 4.0), cap_light);
        if s.surface == Surface::Rubber {
            for k in 0..(len / 24.0) as i32 {
                let x = (k as f32 + 0.5) * 24.0;
                b.circle(a + u * x - normal * (LINE + 9.0), 3.2, cap_light);
            }
        }
        if s.surface == Surface::Normal {
            growth(&mut b, theme, p, a, u, normal, len, seed + i as u32 * 17);
        }
    }
    b
}

/// Thin deck with brackets and little arrows underneath: "you can come through here".
fn one_way(b: &mut Brush, world: &Xf, hull: &[Vector2], inner: &[Vector2], p: &Palette) {
    let (mid, half) = bounds(inner);
    let up = if world.vec(v2(0.0, -1.0)).y <= 0.0 { -1.0 } else { 1.0 };
    let n = ((half.x * 2.0) / 46.0).max(1.0) as i32;
    for i in 0..n {
        let x = mid.x - half.x + half.x * 2.0 * (i as f32 + 0.5) / n as f32;
        let y = mid.y - up * (half.y + 17.0);
        let c = fade(p.cap_light, 0.42);
        b.line(v2(x - 8.0, y - up * 6.0), v2(x, y), 4.0, c);
        b.line(v2(x + 8.0, y - up * 6.0), v2(x, y), 4.0, c);
    }
    b.poly(hull, p.line);
    let deck = mix(p.cap, p.body[0], 0.3);
    b.poly_with(inner, |q| {
        if (q.y - mid.y) * up > 0.0 { lighter(deck, 0.25) } else { darker(deck, 0.2) }
    });
    let planks = ((half.x * 2.0) / 38.0) as i32;
    for i in 1..planks {
        let x = mid.x - half.x + half.x * 2.0 * i as f32 / planks as f32;
        b.line(v2(x, mid.y - half.y + 2.0), v2(x, mid.y + half.y - 2.0), 2.5, fade(p.line, 0.55));
    }
    let edge = mid.y + up * half.y;
    let top = clip_half(inner, v2(0.0, edge - up * 4.0), v2(0.0, -up));
    b.poly(&top, p.cap_light);
}

/// Texture inside a platform.
fn details(
    b: &mut Brush,
    s: &StaticDef,
    theme: Theme,
    p: &Palette,
    body: [Color; 2],
    inner: &[Vector2],
    seed: u32,
) {
    let (mid, half) = bounds(inner);
    let at = |i: u32| {
        let k = seed * 1009 + i * 7;
        mid + v2((hash(k) * 2.0 - 1.0) * half.x, (hash(k + 1) * 2.0 - 1.0) * half.y)
    };
    let room = |q: Vector2| -distance_to(inner, q).0;
    let amount = ((half.x * half.y / 1500.0) as u32).clamp(2, 60);
    let (light, dark) = (lighter(body[0], 0.12), darker(body[1], 0.22));
    if s.surface == Surface::Ice || theme == Theme::Glacier {
        // slanted glints
        for i in 0..amount / 2 + 2 {
            let q = at(i);
            let (w, h) = (6.0 + 10.0 * hash(i + seed), half.y * 2.0);
            let bar =
                [v2(-w + h, -h), v2(w + h, -h), v2(w - h, h), v2(-w - h, h)].map(|k| q + k * 0.5);
            b.poly(&clip(&bar, inner), fade(Color::WHITE, 0.09));
        }
        return;
    }
    match theme {
        Theme::Carnival => {
            // Slanted stripes, like everything there.
            let mut x = -half.x - half.y;
            while x < half.x + half.y {
                let bar = [
                    v2(x + half.y, -half.y),
                    v2(x + half.y + 15.0, -half.y),
                    v2(x - half.y + 15.0, half.y),
                    v2(x - half.y, half.y),
                ];
                b.poly(&clip(&bar.map(|q| q + mid), inner), fade(rgb(0xf0c9a0), 0.2));
                x += 34.0;
            }
        }
        Theme::Candy => {
            // Chocolate with cream in it, and sprinkles.
            let cream = rect_points(mid + v2(0.0, half.y * 0.25), v2(half.x, half.y * 0.13));
            b.poly(&clip(&cream, inner), fade(rgb(0xffe6d0), 0.75));
            for i in 0..amount {
                let q = at(i);
                if room(q) > 9.0 {
                    let c = rgb([0xff8fb8, 0x8ff0d0, 0xffe28a, 0xa9c8ff][i as usize % 4]);
                    let d = dir(hash(i + 3) * PI) * 4.5;
                    b.line(q - d, q + d, 4.0, fade(c, 0.75));
                }
            }
        }
        Theme::Playroom => {
            // Building blocks: joints, with a stud of its own colour in each.
            let n = (half.x / 34.0).round().max(1.0) as i32;
            let hues = [0xc8504a, 0x3f74b8, 0x4a9a5c, 0xd9a03a];
            let cell = half.x / n as f32;
            for i in 0..n {
                let x = mid.x - half.x + cell * (2 * i + 1) as f32;
                let hue = rgb(hues[((hash(seed * 31 + i as u32) * 4.0) as usize).min(3)]);
                let block = rect_points(v2(x, mid.y), v2(cell - 1.5, half.y));
                let block = clip(&block, inner);
                b.poly_with(&block, |q| {
                    darker(hue, 0.12 + 0.3 * ((q.y - mid.y) / half.y * 0.5 + 0.5))
                });
                if half.y > 26.0 {
                    let r = (cell * 0.45).min(half.y * 0.4);
                    b.ring(v2(x, mid.y), r, 4.0, fade(Color::WHITE, 0.14));
                }
            }
        }
        Theme::Fungus => {
            for i in 0..amount {
                let q = at(i);
                let r = 3.0 + 6.0 * hash(i * 3 + seed);
                if room(q) > r + 5.0 {
                    let glow = hash(i + seed + 5) > 0.72;
                    b.circle(q, r, if glow { fade(p.cap, 0.5) } else { fade(dark, 0.7) });
                }
            }
        }
        Theme::Foundry | Theme::Orbit => {
            let panels = (half.x / 75.0).round().max(1.0) as i32;
            for i in 1..panels {
                let x = mid.x - half.x + 2.0 * half.x * i as f32 / panels as f32;
                let seam = rect_points(v2(x, mid.y), v2(1.8, half.y));
                b.poly(&clip(&seam, inner), dark);
            }
            for i in 0..panels {
                for (sx, sy) in [(-1.0, -0.3), (1.0, -0.3), (-1.0, 1.0), (1.0, 1.0)] {
                    let cell = half.x / panels as f32;
                    let x = mid.x - half.x + cell * (2 * i + 1) as f32 + sx * (cell - 13.0);
                    let q = v2(x, mid.y + sy * (half.y - 11.0));
                    if room(q) > 7.0 && half.y > 14.0 {
                        b.circle(q, 4.0, dark);
                        b.circle(q - v2(0.8, 1.0), 2.6, light);
                    }
                }
            }
        }
        Theme::Desert => {
            let mut y = -half.y + 30.0;
            while y < half.y {
                let k = |x: f32| (x * 0.02 + y).sin() * 4.0;
                let bar = [
                    v2(-half.x, y + k(0.0)),
                    v2(half.x, y - k(3.0)),
                    v2(half.x, y + 7.0),
                    v2(-half.x, y + 9.0),
                ];
                b.poly(&clip(&bar.map(|q| q + mid), inner), fade(light, 0.45));
                y += 28.0;
            }
        }
        Theme::Neon => {
            for i in 0..amount.min(16) {
                let q = at(i);
                if room(q) > 14.0 {
                    let r = (room(q) - 8.0).min(40.0);
                    let turn = dir((hash(i + seed) * 4.0).floor() * FRAC_PI_2);
                    let c = fade(p.cap, 0.2);
                    b.line(q, q + turn * r, 2.5, c);
                    b.circle(q, 4.0, c);
                }
            }
        }
        _ => {
            // stones
            for i in 0..amount {
                let q = at(i);
                let r = 4.0 + 8.0 * hash(i * 3 + seed);
                if room(q) > r + 5.0 {
                    let c = if hash(i + 5) > 0.5 { light } else { dark };
                    let xf = Xf::new(q, hash(i) * 0.8 - 0.4);
                    let stone = rounded(&rect_points(v2(0.0, 0.0), v2(r * 1.4, r)), r * 0.8);
                    b.poly(&xf.all(&stone), fade(c, 0.6));
                }
            }
        }
    }
}

/// Little things standing on top edges.
#[allow(clippy::too_many_arguments)]
fn growth(
    b: &mut Brush,
    theme: Theme,
    p: &Palette,
    a: Vector2,
    u: Vector2,
    up: Vector2,
    len: f32,
    seed: u32,
) {
    match theme {
        Theme::Meadow | Theme::Cloudtop => {
            for k in 0..(len / 34.0) as u32 {
                let x = 12.0 + (len - 24.0) * hash(seed + k * 3);
                let foot = a + u * x - up * 3.0;
                for (lean, h) in [(-0.45, 9.0), (0.0, 13.0), (0.5, 8.0)] {
                    let tip = foot + up * (h + 4.0 * hash(seed + k)) + u * (lean * 9.0);
                    b.taper(
                        foot + u * (lean * 5.0),
                        tip,
                        4.5,
                        1.0,
                        mix(p.cap, p.cap_light, 0.3 + lean),
                    );
                }
                if hash(seed + k * 11) > 0.72 {
                    let head = foot + up * 19.0;
                    b.line(foot, head, 2.0, p.cap);
                    for i in 0..5 {
                        b.circle(head + dir(i as f32 * TAU / 5.0) * 4.2, 3.0, Color::WHITE);
                    }
                    b.circle(head, 2.8, p.accent);
                }
            }
        }
        Theme::Dusk => {
            for k in 0..(len / 150.0) as u32 {
                if hash(seed + k * 5) < 0.45 {
                    continue;
                }
                // glowing mushroom
                let foot = a + u * (16.0 + (len - 32.0) * hash(seed + k * 3)) - up * 2.0;
                let h = 9.0 + 7.0 * hash(seed + k);
                let xf = Xf::at(foot + up * h);
                b.line(foot, foot + up * h, 4.0, p.cap_light);
                let hat =
                    [v2(-9.0, 1.0), v2(-7.0, -5.0), v2(0.0, -9.0), v2(7.0, -5.0), v2(9.0, 1.0)];
                b.poly(&inset(&xf.all(&hat), -2.5), p.line);
                b.poly(&xf.all(&hat), p.accent);
                b.circle(xf.p(v2(-2.0, -4.0)), 1.8, Color::WHITE);
            }
        }
        Theme::Lagoon => {
            for k in 0..(len / 120.0) as u32 {
                let foot = a + u * (18.0 + (len - 36.0) * hash(seed + k * 3)) - up * 2.0;
                if hash(seed + k * 5) < 0.5 {
                    // a tuft of dune grass
                    for (lean, h) in [(-0.7, 16.0), (-0.25, 23.0), (0.2, 21.0), (0.65, 14.0)] {
                        let tip = foot + up * h + u * (lean * 16.0);
                        b.taper(foot + u * (lean * 7.0), tip, 5.0, 1.2, rgb(0x5fae6b));
                    }
                } else {
                    // a shell
                    let xf = Xf::at(foot + up * 3.0);
                    for i in 0..5 {
                        let spread = (i as f32 - 2.0) * 0.45;
                        let tip = up.rotated(spread) * 11.0;
                        b.taper(xf.origin(), xf.origin() + tip, 5.0, 8.5, p.line);
                    }
                    for i in 0..5 {
                        let spread = (i as f32 - 2.0) * 0.45;
                        let tip = up.rotated(spread) * 10.0;
                        let c = if i % 2 == 0 { rgb(0xffb9a3) } else { rgb(0xffe0d0) };
                        b.taper(xf.origin(), xf.origin() + tip, 2.5, 5.5, c);
                    }
                }
            }
        }
        Theme::Orbit => {
            // Position lights.
            for x in [16.0, len - 16.0].iter().take(if len > 90.0 { 2 } else { 0 }) {
                let foot = a + u * *x;
                b.line(foot - up * 2.0, foot + up * 9.0, 6.0, p.line);
                b.circle(foot + up * 10.0, 6.0, p.line);
                b.circle(foot + up * 10.0, 4.0, p.accent);
            }
        }
        Theme::Carnival => {
            // Lamps along the edge.
            for k in 0..(len / 44.0) as u32 {
                let q = a + u * (22.0 + k as f32 * 44.0) + up * -9.0;
                b.circle(q, 5.0, p.line);
                b.circle(q, 3.4, rgb([0xfff3c0, 0xff8f7a][k as usize % 2]));
            }
        }
        Theme::Candy => {
            for k in 0..(len / 130.0) as u32 {
                if hash(seed + k * 5) < 0.4 {
                    continue;
                }
                // a gumdrop
                let q = a + u * (18.0 + (len - 36.0) * hash(seed + k * 3));
                let c = rgb([0xff7fae, 0x7fe0c0, 0xffcf6a][(k + seed) as usize % 3]);
                b.circle(q + up * 3.0, 11.0, p.line);
                b.circle(q + up * 3.0, 8.0, c);
                b.circle(q + up * 6.0 - u * 2.5, 2.2, fade(Color::WHITE, 0.8));
            }
        }
        Theme::Fungus => {
            for k in 0..(len / 74.0) as u32 {
                let foot = a + u * (14.0 + (len - 28.0) * hash(seed + k * 3)) - up * 2.0;
                let (h, r) = (8.0 + 16.0 * hash(seed + k), 7.0 + 5.0 * hash(seed + k + 9));
                let c = if k % 2 == 0 { p.accent } else { p.cap_light };
                let top = foot + up * h;
                b.line(foot, top, 4.0, rgb(0xcfd8d0));
                let hat: Vec<_> = (0..=8)
                    .map(|i| i as f32 / 8.0 * PI)
                    .map(|w| top + u * (w.cos() * r) + up * (w.sin() * r * 0.8))
                    .collect();
                b.poly(&inset(&hat, -2.5), p.line);
                b.poly(&hat, c);
                b.circle(top + up * r * 0.4, 1.8, Color::WHITE);
            }
        }
        Theme::Playroom => {
            // Studs, to put the next block on.
            for k in 0..(len / 68.0) as u32 {
                let q = a + u * (34.0 + k as f32 * 68.0);
                let stud =
                    [q - u * 13.0, q + u * 13.0, q + u * 11.0 + up * 6.0, q - u * 11.0 + up * 6.0];
                b.poly(&stud, p.line);
                b.line(q - u * 9.0 + up * 1.5, q + u * 9.0 + up * 1.5, 5.0, p.cap);
            }
        }
        _ => {}
    }
}

fn icicles(b: &mut Brush, world: &Xf, raw: &[Vector2], p: &Palette, seed: u32) {
    let n = raw.len();
    let sign = if area(raw) > 0.0 { 1.0 } else { -1.0 };
    for i in 0..n {
        let (a, c) = (raw[i], raw[(i + 1) % n]);
        let len = (c - a).length().max(1.0);
        let u = (c - a) / len;
        let out = v2(u.y, -u.x) * sign;
        if world.vec(out).y < 0.8 {
            continue;
        }
        for k in 0..(len / 26.0) as u32 {
            let r = hash(seed * 7 + k);
            let foot = a + u * (10.0 + (len - 20.0) * hash(seed + k * 3)) - out * 5.0;
            let tip = foot + out * (12.0 + 22.0 * r);
            b.taper(foot, tip + out * 3.0, 13.0, 3.0, p.line);
            b.taper(foot, tip, 7.0, 1.5, p.cap);
        }
    }
}

// ---------------------------------------------------------------- hazards

fn lava(b: &mut Brush, glow: &mut Brush, h: &Hazard, t: f32) {
    let (hot, mid, deep) = (rgb(0xffe27a), rgb(0xff8a1f), rgb(0xc2301a));
    let (c, half) = bounds(&h.outline);
    b.poly(&h.xf.all(&inset(&h.outline, -3.0)), rgb(0x5a120d));
    let is_box = matches!(h.def.shape, Shape::Box { .. });
    if is_box {
        // Columns with a rolling surface.
        let n = (half.x / 13.0).ceil().max(2.0) as i32;
        let x = |i: i32| c.x - half.x + 2.0 * half.x * i as f32 / n as f32;
        let wave = |x: f32| {
            let w = (x * 0.03 + t * 1.7).sin() * 4.0 + (x * 0.071 - t * 2.3).sin() * 2.5;
            c.y - half.y + w * (half.y / 14.0).min(1.0)
        };
        let bed = c.y + half.y;
        for i in 0..n {
            let (l, r) = (x(i), x(i + 1));
            let (yl, yr) = (wave(l), wave(r));
            let layer = |b: &mut Brush, top: f32, low: f32, ct: Color, cb: Color| {
                let lerp = |y: f32, k: f32| y + (bed - y) * k;
                let q = [
                    v2(l, lerp(yl, top)),
                    v2(r, lerp(yr, top)),
                    v2(r, lerp(yr, low)),
                    v2(l, lerp(yl, low)),
                ];
                b.gradient_quad(q.map(|p| h.xf.p(p)), [ct, ct, cb, cb]);
            };
            layer(b, 0.0, 0.5, mid, mix(mid, deep, 0.6));
            layer(b, 0.5, 1.0, mix(mid, deep, 0.6), deep);
            let (a, z) = (h.xf.p(v2(l, yl)), h.xf.p(v2(r, yr)));
            b.line(a, z, 7.0, hot);
        }
        // drifting darker crust
        for i in 0..(half.x / 32.0) as u32 {
            let k = (hash(i) + t * 0.018 * (0.5 + hash(i + 9))).fract();
            let q = v2(
                c.x + (k * 2.0 - 1.0) * (half.x - 24.0),
                c.y + half.y * (hash(i + 5) * 1.2 - 0.4),
            );
            let fade_ends = (k * (1.0 - k) * 12.0).min(1.0);
            let w = 10.0 + 16.0 * hash(i + 2);
            b.oval(&h.xf, q, v2(w, 4.0), fade(rgb(0x8a1f14), 0.5 * fade_ends));
        }
        // bubbles swelling at the surface
        for i in 0..(half.x / 60.0).ceil() as u32 {
            let k = (t * (0.35 + 0.3 * hash(i + 30)) + hash(i + 40)).fract();
            let lap = (t * (0.35 + 0.3 * hash(i + 30)) + hash(i + 40)).floor() as u32;
            let q = v2(c.x + (hash(i * 50 + lap) * 1.8 - 0.9) * half.x, 0.0);
            let r = 11.0 * (k * 1.6).min(1.0);
            if k < 0.85 {
                let at = h.xf.p(v2(q.x, wave(q.x) + 3.0));
                b.circle(at, r, mid);
                b.ring(at, r, 2.5, hot);
            }
        }
    } else {
        b.poly_with(&h.xf.all(&h.outline), |q| {
            mix(mid, deep, (q.y - h.xf.origin().y) / half.y * 0.5 + 0.5)
        });
        b.poly(
            &h.xf.all(&inset(&h.outline, half.y * 0.35)),
            mix(mid, hot, 0.5 + 0.3 * (t * 2.0).sin()),
        );
    }
    let strength = 0.22 + 0.05 * (t * 1.9).sin();
    let n = (half.x / 90.0).ceil().max(1.0) as i32;
    for i in 0..n {
        let x = c.x - half.x + 2.0 * half.x * (i as f32 + 0.5) / n as f32;
        glow.glow(h.xf.p(v2(x, c.y - half.y)), 170.0, fade(rgb(FIRE), strength));
    }
}

fn saw(b: &mut Brush, h: &Hazard, t: f32) {
    let (_, half) = bounds(&h.outline);
    let (at, r) = (h.xf.origin(), half.x.min(half.y));
    let spin = t * 9.0;
    let teeth = ((r / 5.0) as usize).clamp(8, 26);
    let blade = |grow: f32| -> Vec<Vector2> {
        (0..teeth * 2)
            .map(|i| {
                let reach = if i % 2 == 0 { r * 1.06 } else { r * 0.84 };
                // Leaning teeth.
                let a = spin + (i as f32 + if i % 2 == 0 { 0.7 } else { 0.0 }) * PI / teeth as f32;
                at + dir(a) * (reach + grow)
            })
            .collect()
    };
    b.star(at, &blade(4.0), rgb(INK), rgb(INK));
    b.star(at, &blade(-1.0), rgb(STEEL), rgb(0xe9eef8));
    b.ring(at, r * 0.7, r * 0.06, rgb(0x6d7890));
    for i in 0..4 {
        let a = spin + i as f32 * FRAC_PI_2;
        b.circle(at + dir(a) * r * 0.47, r * 0.1, rgb(0x5a6478));
        b.arc(at, r * 0.58, r * 0.05, a + 0.35, a + 0.9, fade(Color::WHITE, 0.7));
    }
    b.circle(at, r * 0.26 + 3.0, rgb(INK));
    b.circle(at, r * 0.26, rgb(DANGER));
    b.circle(at - v2(0.07, 0.08) * r, r * 0.1, rgb(0xffb0a0));
}

fn spikes(b: &mut Brush, h: &Hazard) {
    let ink = rgb(INK);
    let (c, half) = bounds(&h.outline);
    if matches!(h.def.shape, Shape::Ball { .. }) {
        // a mine: spikes all around
        let r = half.x;
        let tips = ((r / 6.0) as usize).clamp(8, 20);
        let at = h.xf.origin();
        let rot = h.xf.vec(v2(1.0, 0.0));
        let rot = rot.y.atan2(rot.x);
        b.poly(&star_points(at, r + 5.0, r * 0.62 + 4.0, tips, rot), ink);
        let pts = star_points(at, r - 1.0, r * 0.62, tips, rot);
        b.star(at, &pts, rgb(0x7b8499), rgb(0xe3e8f2));
        b.circle(at, r * 0.55, rgb(0x4a5266));
        b.circle(at - v2(0.18, 0.18) * r, r * 0.12, rgb(0x9aa6bd));
        return;
    }
    // A tall box is a strip on a wall, pointing towards the middle of the arena.
    let (xf, c, half) = if half.y > half.x * 1.3 {
        let quarter = if h.xf.origin().x < 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
        (h.xf.shift(c).rotate(quarter), v2(0.0, 0.0), v2(half.y, half.x))
    } else {
        (h.xf, c, half)
    };
    let n = (half.x / 14.0).round().max(1.0) as i32;
    let w = half.x / n as f32;
    let foot = c.y + half.y;
    for (grow, pass) in [(4.0, 0), (0.0, 1)] {
        for i in 0..n {
            let x = c.x - half.x + w * (2 * i + 1) as f32;
            let tip = v2(x, c.y - half.y - grow * 1.5);
            let (l, r) = (v2(x - w - grow * 0.6, foot), v2(x + w + grow * 0.6, foot));
            if pass == 0 {
                b.poly(&xf.all(&[tip, r, l]), ink);
            } else {
                b.poly(&xf.all(&[tip, r, v2(x + w * 0.1, foot)]), rgb(0x8d97ad));
                b.poly(&xf.all(&[tip, v2(x + w * 0.1, foot), l]), rgb(0xe3e8f2));
                let k = 0.28;
                let point = [tip, tip + (r - tip) * k, tip + (l - tip) * k];
                b.poly(&xf.all(&point), fade(rgb(DANGER), 0.85));
            }
        }
    }
    let base = rect_points(v2(c.x, foot - 3.0), v2(half.x + 2.0, 6.0));
    b.poly(&xf.all(&rounded(&inset(&base, -3.0), 4.0)), ink);
    b.poly(&xf.all(&rounded(&base, 3.0)), rgb(0x5a6478));
}

fn pad(def: &BouncePadDef) -> Pad {
    // Turn the box so that its launching face is on top.
    let local = def.launch.rotated(-def.rot);
    let quarter = if local.y.abs() >= local.x.abs() {
        if local.y <= 0.0 { 0.0 } else { 2.0 }
    } else if local.x > 0.0 {
        1.0
    } else {
        3.0
    };
    let half = px(def.half);
    let half = if quarter as i32 % 2 == 1 { v2(half.y, half.x) } else { half };
    // Triggers may be too thin to draw a spring in; let it stick out at the top.
    let tall = half.y.max(12.0);
    let xf = Xf::new(px(def.pos), def.rot + quarter * FRAC_PI_2).shift(v2(0.0, half.y - tall));
    Pad { xf, half: v2(half.x, tall), since_used: 9.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tumblefire_core::math::vec2;

    fn map() -> MapDef {
        MapDef {
            half_size: vec2(16.0, 9.0),
            statics: vec![
                StaticDef::block(0.0, 8.0, 24.0, 2.0),
                StaticDef::block(0.0, 0.0, 2.0, 1.0).moving(MotionDef {
                    offset: vec2(4.0, 0.0),
                    period: 2.0,
                    phase: 0.0,
                    spin: 0.0,
                }),
            ],
            bounce_pads: vec![BouncePadDef {
                pos: vec2(0.0, 7.0),
                half: vec2(0.2, 1.0),
                rot: 0.0,
                launch: vec2(20.0, 0.0),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn finds_pits_beside_the_ground() {
        let t = Terrain::new(&map());
        assert_eq!(t.pits.len(), 2);
        assert!((t.pits[0].1 + 720.0).abs() < 13.0 && (t.pits[1].0 - 720.0).abs() < 13.0);
    }

    #[test]
    fn solid_follows_moving_pieces() {
        let mut t = Terrain::new(&map());
        let at = v2(0.0, -20.0);
        let (piece, surface, normal) = t.solid(at).unwrap();
        assert!(piece == 1 && normal.y < -0.9);
        assert!((surface.y + 30.0).abs() < 0.01);
        t.update(1.0, &[], &[], &[], 0.016);
        assert!(t.solid(at).is_none());
        assert_eq!(t.solid(v2(240.0, 0.0)).map(|s| s.0), Some(1));
    }

    #[test]
    fn pads_face_their_launch_direction() {
        let mut t = Terrain::new(&map());
        let (at, facing) = t.pad_used(0).unwrap();
        assert!(facing.x > 0.99);
        assert!((at.x - 12.0).abs() < 0.01, "{at}");
        assert!(t.pad_used(7).is_none());
    }
}
