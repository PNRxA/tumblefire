//! The immovable part of a map: platforms (including scripted ones), hazards, bounce pads and the
//! edges one can fall off.

use super::brush::*;
use super::layers::Flock;
use super::theme::{DANGER, FIRE, INK, Palette, STEEL, palette};
use super::{elements, slab};
use crate::style::colors;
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
                mesh: {
                    let door =
                        map.plates.iter().any(|p| p.doors.iter().any(|d| d.piece as usize == i));
                    slab::platform(s, s.motion.is_some() || door, &palette, i as u32)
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
                    Some((k, *door))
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
        for x in steps(-self.half.x + STEP / 2.0, self.half.x, STEP) {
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
    /// What moves or changes. Slabs go to `flock`, or to `b` with everything else if there is none.
    pub fn paint_moving(
        &self,
        shadow: &mut Brush,
        b: &mut Brush,
        mut flock: Option<&mut Flock>,
        t: f32,
    ) {
        for (i, p) in self.pieces.iter().enumerate() {
            let mut slab = |b: &mut Brush, xf: Xf, heat: f32| {
                let cast: Vec<_> = p.outline.iter().map(|&q| xf.p(q) + SHADOW).collect();
                shadow.poly(&cast, shade());
                let heat = (heat * 8.0).round();
                let tint = rgb(0xff7a4a);
                match &mut flock {
                    Some(f) => f.show(i as u32, heat as u32, &xf, |layer| {
                        let mut hot = Brush::default();
                        hot.append_tinted(&p.mesh, Xf::IDENTITY, tint, heat / 8.0);
                        layer.show(&hot);
                    }),
                    None => b.append_tinted(&p.mesh, xf, tint, heat / 8.0),
                }
            };
            if p.crumble.is_some() {
                p.paint_crumbling(slab, b, self.palette.cap_light, t);
            } else if p.brick.is_some() {
                p.paint_brick(slab, b, &self.palette);
            } else if p.motion.is_some() {
                slab(b, p.xf, 0.0);
            } else if let Some((k, _)) = &p.door {
                slab(b, p.xf, 0.0);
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
        let color = elements::plate_color(k);
        let c = fade(color, 0.75);
        let (from, shut) = (px(self.plates[k].pos), px(p.pos));
        // Along the walls, as electricians like it.
        let corner = v2(shut.x, from.y);
        for (a, z) in [(from, corner), (corner, shut)] {
            if (z - a).length() < 1.0 {
                continue;
            }
            // Insulation in the colour of the button, held by clips.
            b.line(a, z, 9.0, fade(rgb(INK), 0.75));
            b.line(a, z, 4.0, mix(color, rgb(INK), 0.25));
            let (u, n) = ((z - a).normalized_or_zero(), ((z - a).length() / 90.0) as i32);
            for i in 1..n {
                let at = a + (z - a) * (i as f32 / n as f32);
                let clip = rect_points(at, v2(3.0, 3.0) + v2(u.y.abs(), u.x.abs()) * 5.0);
                b.poly(&inset(&clip, -2.0), rgb(INK));
                b.poly(&clip, rgb(STEEL));
            }
        }
        let open = Xf::new(px(p.pos + door.offset), p.rot).all(&inset(&p.outline, 3.0));
        for (i, &a) in open.iter().enumerate() {
            let z = open[(i + 1) % open.len()];
            let n = ((z - a).length() / 24.0).ceil().max(1.0) as i32;
            for j in 0..n {
                b.circle(a + (z - a) * (j as f32 / n as f32), 2.4, c);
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
        // A slot in the wall with greased edges, and a bolt at either end.
        let ink = fade(rgb(INK), 0.62);
        b.line(from, to, 13.0, ink);
        b.line(from, to, 7.0, fade(rgb(0x5d5956), 0.8));
        b.line(from, to, 3.0, ink);
        for end in [from, to] {
            b.circle(end, 11.0, fade(rgb(INK), 0.8));
            b.circle(end, 7.0, rgb(0x8f8a83));
            b.line(end - v2(4.0, 2.0), end + v2(4.0, 2.0), 2.6, rgb(INK));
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
            let accent = rgb(0x17c9a4);
            let (ink, steel) = (self.palette.line, rgb(colors::STEEL_LIGHT));
            let foot = rect_points(v2(0.0, h - 5.0), v2(w, 5.0));
            let plate_y = -h + 6.0 - lift;
            let plate = rect_points(v2(0.0, plate_y), v2(w, 8.0));
            shadow.poly(&p.xf.all(&plate).iter().map(|&q| q + SHADOW).collect::<Vec<_>>(), shade());
            b.poly(&p.xf.all(&inset(&foot, -LINE)), ink);
            b.poly(&p.xf.all(&foot), rgb(0x6c6761));
            // Springs out of a mattress, or a car.
            let top = plate_y + 6.0;
            let coils = 6;
            let y = |i: i32| top + (h - 8.0 - top) * i as f32 / coils as f32;
            for k in [-0.6, 0.0, 0.6] {
                let wide = (w * 0.24).min(17.0);
                let coil: Vec<_> = (0..=coils)
                    .map(|i| v2(w * k + if i % 2 == 0 { wide } else { -wide }, y(i)))
                    .collect();
                b.polyline(&p.xf.all(&coil), 9.0, ink);
                b.polyline(&p.xf.all(&coil), 4.5, steel);
            }
            b.poly(&p.xf.all(&inset(&plate, -LINE)), ink);
            b.poly(&p.xf.all(&plate), accent);
            b.line(
                p.xf.p(v2(-w + 3.0, plate_y - 6.0)),
                p.xf.p(v2(w - 3.0, plate_y - 6.0)),
                3.5,
                rgb(colors::PAPER_WHITE),
            );
            // Which way is up, stencilled on it; at both ends worn to the steel.
            for i in -1..=1 {
                let x = i as f32 * (w * 0.5).min(30.0);
                let mark =
                    [v2(x - 7.0, plate_y + 5.0), v2(x, plate_y - 2.0), v2(x + 7.0, plate_y + 5.0)];
                b.polyline(&p.xf.all(&mark), 3.4, rgb(INK));
            }
            for s in [-1.0, 1.0] {
                let chip = [
                    v2(w, 8.0),
                    v2(w - 9.0, 8.0),
                    v2(w - 4.0, 2.0),
                    v2(w - 6.0, -3.0),
                    v2(w, -4.0),
                ];
                b.poly(&p.xf.all(&chip.map(|q| v2(q.x * s, q.y + plate_y))), rgb(0x9b9a98));
            }
            // chevrons floating off in the launch direction
            for i in 0..2 {
                let k = (t * 0.9 + i as f32 * 0.5).fract();
                let y = -h - 14.0 - k * 34.0;
                let show = (1.0 - k) * (k * 6.0).min(1.0);
                let mark = [v2(-13.0, y), v2(0.0, y - 9.0), v2(13.0, y)];
                b.polyline(&p.xf.all(&mark), 10.0, fade(ink, 0.7 * show));
                b.polyline(&p.xf.all(&mark), 5.0, fade(accent, show));
            }
            glow.glow(p.xf.p(v2(0.0, -h)), w * 1.5, fade(accent, 0.08 + 0.6 * (-s * 5.0).exp()));
        }
    }

    /// Warns about edges one can fall off.
    pub fn paint_pits(&self, b: &mut Brush, dots: &mut Brush, t: f32) {
        let danger = rgb(DANGER);
        let bottom = self.half.y + 40.0;
        for &(l, r) in &self.pits {
            let (deep, clear) = (fade(danger, 0.9), fade(danger, 0.0));
            let pulse = 104.0 + 14.0 * (t * 2.2).sin();
            // Ends inside the arena taper off, except behind the walls that cause them.
            let soft = 26.0;
            let top = bottom - 40.0 - pulse;
            for (x0, x1, c0, c1) in
                [(l - soft, l, clear, deep), (l, r, deep, deep), (r, r + soft, deep, clear)]
            {
                dots.gradient_quad(
                    [v2(x0, top), v2(x1, top), v2(x1, bottom), v2(x0, bottom)],
                    [clear, clear, c1, c0],
                );
            }
            let n = ((r - l) / 74.0).max(1.0) as i32;
            for i in 0..n {
                let x = l + (r - l) * (i as f32 + 0.5) / n as f32;
                let k = (t * 0.55 + hash(i as u32) * 0.35).fract();
                let y = self.half.y - 52.0 + k * 42.0;
                let mark = [v2(x - 13.0, y - 9.0), v2(x, y), v2(x + 13.0, y - 9.0)];
                b.polyline(&mark, 11.0, fade(rgb(INK), 0.8 * (k * PI).sin()));
                b.polyline(&mark, 5.5, fade(danger, (k * PI).sin()));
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
    pub fn still(&self) -> bool {
        self.motion.is_none()
            && self.crumble.is_none()
            && self.brick.is_none()
            && self.door.is_none()
    }
    /// Not there at the moment.
    pub fn gone(&self) -> bool {
        self.gone
    }
    /// Cracks more and more, and leaves a dotted outline if it will be back.
    fn paint_brick(&self, mut slab: impl FnMut(&mut Brush, Xf, f32), b: &mut Brush, p: &Palette) {
        if self.gone {
            if let (Some(left), Some(def)) = (self.left, self.brick) {
                self.paint_outline(b, p.cap_light, 1.0 - left / def.back);
            }
            return;
        }
        slab(b, self.xf, 0.0);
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
    fn paint_crumbling(
        &self,
        mut slab: impl FnMut(&mut Brush, Xf, f32),
        b: &mut Brush,
        line: Color,
        t: f32,
    ) {
        let Some(def) = self.crumble else { return };
        if self.gone {
            return self.paint_outline(b, line, 1.0 - self.left.unwrap_or(0.0) / def.gone.max(0.1));
        }
        let Some(left) = self.left else { return slab(b, self.xf, 0.0) };
        let k = 1.0 - (left / def.delay.max(0.1)).clamp(0.0, 1.0);
        let shake = v2((t * 71.0).sin(), (t * 93.0).cos()) * (1.0 + 3.5 * k);
        slab(b, self.xf.moved(shake + v2(0.0, 4.0 * k)), k * (0.35 + 0.25 * (t * 30.0).sin()));
    }
    fn paint(&self, shadow: &mut Brush, b: &mut Brush) {
        let world: Vec<_> = self.outline.iter().map(|&p| self.xf.p(p) + SHADOW).collect();
        shadow.poly(&world, shade());
        b.append(&self.mesh, self.xf);
    }
}

pub fn shade() -> Color {
    Color::from_rgba(0.03, 0.02, 0.03, 0.38)
}

// ---------------------------------------------------------------- hazards

fn lava(b: &mut Brush, glow: &mut Brush, h: &Hazard, t: f32) {
    let (hot, mid, deep) = (rgb(0xffd84a), rgb(0xf57a1c), rgb(0xb8301c));
    let (c, half) = bounds(&h.outline);
    b.poly(&h.xf.all(&inset(&h.outline, -3.0)), rgb(INK));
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
            // Flat tones, as printed: each has its own wave.
            let step = |k: f32| {
                let at = |x: f32| 0.055 * (x * 0.021 + t * 0.7 + k * 2.4).sin() + k;
                (at(l) + at(r)) * 0.5
            };
            let (first, second) = (step(0.3), step(0.62));
            layer(b, 0.0, first, mid, mid);
            layer(b, first, second, mix(mid, deep, 0.55), mix(mid, deep, 0.55));
            layer(b, second, 1.0, deep, darker(deep, 0.35));
            let (a, z) = (h.xf.p(v2(l, yl)), h.xf.p(v2(r, yr)));
            let up = h.xf.vec(v2(0.0, -4.0));
            b.line(a + up, z + up, 6.0, rgb(INK));
            b.line(a, z, 6.5, hot);
        }
        // drifting darker crust
        for i in 0..(half.x / 32.0) as u32 {
            let k = (hash(i) + t * 0.018 * (0.5 + hash(i + 9))).fract();
            let q = v2(
                c.x + (k * 2.0 - 1.0) * (half.x - 24.0),
                c.y + half.y * (hash(i + 5) * 1.2 - 0.4),
            );
            let fade_ends = (k * (1.0 - k) * 12.0).min(1.0);
            let w = (10.0 + 16.0 * hash(i + 2)) * fade_ends;
            // Slabs of crust with a hot lower edge.
            let slab = |dy: f32, k: f32| {
                [(-1.0, 0.1), (-0.5, -0.7), (0.4, -0.8), (1.0, 0.0), (0.5, 0.8), (-0.6, 0.7)]
                    .map(|(x, y)| h.xf.p(q + v2(x * w * k, y * 6.0 * k + dy)))
            };
            if w > 3.0 {
                b.poly(&slab(2.5, 1.0), hot);
                b.poly(&slab(0.0, 1.0), rgb(0x3a1412));
            }
        }
        // bubbles swelling at the surface
        for i in 0..(half.x / 60.0).ceil() as u32 {
            let k = (t * (0.35 + 0.3 * hash(i + 30)) + hash(i + 40)).fract();
            let lap = (t * (0.35 + 0.3 * hash(i + 30)) + hash(i + 40)).floor() as u32;
            let q = v2(c.x + (hash(i * 50 + lap) * 1.8 - 0.9) * half.x, 0.0);
            let r = 11.0 * (k * 1.6).min(1.0);
            if k < 0.85 {
                let at = h.xf.p(v2(q.x, wave(q.x) + 3.0));
                b.circle(at, r + 3.0, rgb(INK));
                b.circle(at, r, hot);
                b.circle(at + v2(0.12, 0.15) * r, r * 0.74, mid);
                b.circle(at - v2(0.35, 0.38) * r, r * 0.2, rgb(0xfff4c8));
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
    // Lines of motion around it.
    for i in 0..3 {
        let a = t * 5.0 + i as f32 * TAU / 3.0;
        for (w, c) in [(8.0, rgb(INK)), (3.5, rgb(colors::PAPER))] {
            b.arc(at, r * 1.24, w, a, a + 0.62, c);
        }
    }
    b.star(at, &blade(9.0), rgb(INK), rgb(INK));
    b.star(at, &blade(5.0), rgb(DANGER), rgb(DANGER));
    b.star(at, &blade(-2.5), rgb(0xb9b5ac), rgb(0xece8de));
    b.ring(at, r * 0.76, 3.0, rgb(INK));
    b.circle(at, r * 0.62, rgb(DANGER));
    // Quarters like on a sign for a test of crashes: it can be seen how fast it turns.
    for i in 0..2 {
        let a = spin + i as f32 * PI;
        let mut quarter = vec![at];
        quarter.extend((0..=6).map(|k| at + dir(a + FRAC_PI_2 * k as f32 / 6.0) * r * 0.62));
        b.poly(&quarter, rgb(colors::PAPER));
    }
    b.ring(at, r * 0.62, 3.5, rgb(INK));
    b.circle(at, r * 0.2 + 3.0, rgb(INK));
    b.circle(at, r * 0.2, rgb(0xb9b5ac));
    let slot = dir(spin) * r * 0.13;
    b.line(at - slot, at + slot, 3.0, rgb(INK));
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
        let star = |b: &mut Brush, far: f32, near: f32, c: Color| {
            b.star(at, &star_points(at, far, near, tips, rot), c, c);
        };
        star(b, r + 6.0, r * 0.62 + 5.0, ink);
        star(b, r + 1.0, r * 0.62, rgb(DANGER));
        // Red only at the tips.
        let inner = star_points(at, r + 1.0, r * 0.62, tips, rot);
        for i in 0..tips {
            let tip = inner[i * 2];
            let (l, n) = (inner[(i * 2 + tips * 2 - 1) % (tips * 2)], inner[i * 2 + 1]);
            b.poly(&[l, l.lerp(tip, 0.5), n.lerp(tip, 0.5), n], rgb(0xe4e0d6));
        }
        b.circle(at, r * 0.62, ink);
        b.circle(at, r * 0.55, rgb(0x6c6761));
        for i in 0..6 {
            let d = dir(rot + 0.3 + i as f32 * TAU / 6.0);
            b.circle(at + d * r * 0.4, r * 0.055 + 1.0, ink);
        }
        b.arc(at, r * 0.42, r * 0.09, PI, PI * 1.5, fade(Color::WHITE, 0.6));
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
            // Rods that were cut off by hand: none stands quite straight.
            let lean = (hash(i as u32 * 7 + 3) - 0.5) * w * 0.5;
            let tip = v2(x + lean, c.y - half.y - grow * 1.5);
            let (l, r) = (v2(x - w - grow * 0.6, foot), v2(x + w + grow * 0.6, foot));
            if pass == 0 {
                b.poly(&xf.all(&[tip, r, l]), ink);
            } else {
                b.poly(&xf.all(&[tip, r, v2(x + w * 0.1, foot)]), rgb(0x8f8b85));
                b.poly(&xf.all(&[tip, v2(x + w * 0.1, foot), l]), rgb(0xe4e0d6));
                let k = 0.42;
                let point = [tip, tip + (r - tip) * k, tip + (l - tip) * k];
                b.poly(&xf.all(&point), rgb(DANGER));
            }
        }
    }
    let base = rect_points(v2(c.x, foot - 3.0), v2(half.x + 2.0, 6.5));
    b.poly(&xf.all(&inset(&base, -4.0)), ink);
    b.poly(&xf.all(&base), rgb(0x8f8a83));
    for i in 0..=n {
        let x = c.x - half.x + 2.0 * half.x * i as f32 / n as f32;
        b.circle(xf.p(v2(x.clamp(c.x - half.x + 4.0, c.x + half.x - 4.0), foot - 3.0)), 2.4, ink);
    }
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

    /// The largest pieces that `ServerMsg::is_sane` lets pass; there may be almost 200 of them.
    #[test]
    fn huge_pieces_are_not_too_much_work() {
        let themes: Vec<Theme> = (0..=u8::MAX).filter_map(|i| decode(&[i]).ok()).collect();
        assert!(themes.len() > 10);
        for theme in themes {
            let piece = StaticDef::block(0.0, 0.0, 128.0, 128.0);
            for piece in [piece.clone().brick(60.0, 5.0), piece] {
                let map = MapDef { theme, statics: vec![piece], ..map() };
                let points = Terrain::new(&map).pieces[0].mesh.points.len();
                assert!(points < 100_000, "{points} for {theme:?}");
            }
        }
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
