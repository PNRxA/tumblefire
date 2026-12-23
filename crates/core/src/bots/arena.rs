//! What a bot knows about the level: solid shapes, hazards and bounce pads as signed distance
//! fields, at one moment. Built from protocol types only, so it works on either side of a
//! connection.

use super::nav::Grid;
use crate::Vec2;
use crate::math::{self, vec2};
use crate::protocol::*;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

/// What thinking may cost per tick, in terms of [`Arena::work`], for all the bots together. Eight
/// experts on a built-in map take a tenth of it on average, and hardly ever more than half. Where it
/// does not suffice, they change their minds less often. A million takes three milliseconds or so.
pub const THINKING: u64 = 800_000;

/// What a bot needs to know about the rules and the state of the round.
#[derive(Clone, Debug, Default)]
pub struct Brief {
    pub teams: BTreeMap<PlayerId, u8>,
    pub friendly_fire: bool,
    /// Bullets only shove.
    pub harmless: bool,
    pub hill: Option<HillZone>,
    /// Who has the bomb.
    pub bomb: Option<PlayerId>,
}

impl Brief {
    pub fn allies(&self, a: PlayerId, b: PlayerId) -> bool {
        a != b && self.teams.get(&a).is_some_and(|t| self.teams.get(&b) == Some(t))
    }
    /// Whether a bullet is no danger to `me` because of who fired it.
    pub fn trusts(&self, bullet: &BulletState, me: PlayerId) -> bool {
        self.harmless || (!self.friendly_fire && self.allies(bullet.owner, me))
    }
}

/// Everything happening in the arena on one tick.
pub struct Arena<'a> {
    pub map: &'a MapInstance,
    pub tick: Tick,
    pub closing: f32,
    pub players: &'a [PlayerState],
    pub bullets: &'a [BulletState],
    pub solids: Vec<Solid<'a>>,
    pub hazards: Vec<Solid<'a>>,
    pub brief: Brief,
    /// Of all polygons, one after another.
    edges: Vec<Edge>,
    grid: OnceCell<Arc<Grid>>,
    work: Cell<u64>,
    allowance: Cell<u64>,
}

/// A placed shape, drifting at constant velocity (good enough for a second or two).
pub struct Solid<'a> {
    shape: Cow<'a, Shape>,
    /// Of a polygon, in [`Arena::edges`], and the corners of the box around it.
    edges: Range<usize>,
    bounds: (Vec2, Vec2),
    pub pos: Vec2,
    pub vel: Vec2,
    sin_cos: (f32, f32),
    /// Radius of a circle around `pos` that contains the shape.
    reach: f32,
    pub one_way: bool,
    pub prop: bool,
    pub moving: bool,
    /// See [`StaticDef::belt`].
    pub belt: f32,
}

/// Everything about a side of a polygon that does not depend on where one looks at it from.
struct Edge {
    from: Vec2,
    along: Vec2,
    /// `along` squared.
    square: f32,
    /// Outwards.
    normal: Vec2,
}

/// A circle touching something.
#[derive(Clone, Copy)]
pub struct Touch {
    /// From the shape's surface to the point asked about; negative inside.
    pub dist: f32,
    /// Away from the shape.
    pub normal: Vec2,
    pub index: usize,
}

impl<'a> Solid<'a> {
    fn new(shape: Cow<'a, Shape>, pos: Vec2, rot: f32) -> Self {
        let reach = match &*shape {
            Shape::Ball { radius } => *radius,
            Shape::Box { half } => half.length(),
            Shape::Poly { points } => points.iter().map(|p| p.length()).fold(0.0, f32::max),
        };
        Self {
            shape,
            edges: 0..0,
            bounds: (Vec2::ZERO, Vec2::ZERO),
            pos,
            vel: Vec2::ZERO,
            sin_cos: (math::sin(rot), math::cos(rot)),
            reach,
            one_way: false,
            prop: false,
            moving: false,
            belt: 0.0,
        }
    }

    fn scripted(shape: &'a Shape, pos: Vec2, rot: f32, motion: Option<MotionDef>, t: f32) -> Self {
        let Some(m) = motion else { return Self::new(Cow::Borrowed(shape), pos, rot) };
        let (now, rot_now) = m.pose(pos, rot, t);
        let (soon, _) = m.pose(pos, rot, t + 0.4);
        let mut solid = Self::new(Cow::Borrowed(shape), now, rot_now);
        solid.vel = (soon - now) * (1.0 / 0.4);
        solid.moving = true;
        solid
    }

    /// Gets a polygon ready for [`Solid::touch`].
    fn trace_outline(&mut self, edges: &mut Vec<Edge>) {
        let Shape::Poly { points } = &*self.shape else { return };
        let sides = || (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()]));
        let area: f32 = sides().map(|(a, b)| a.x * b.y - a.y * b.x).sum();
        let start = edges.len();
        edges.extend(sides().map(|(from, to)| {
            let along = to - from;
            let normal = (vec2(along.y, -along.x) * area.signum()).normalize_or(UP);
            Edge { from, along, square: along.dot(along).max(1e-9), normal }
        }));
        self.edges = start..edges.len();
        self.bounds = points
            .iter()
            .fold((vec2(f32::MAX, f32::MAX), vec2(f32::MIN, f32::MIN)), |(lo, hi), p| {
                (vec2(lo.x.min(p.x), lo.y.min(p.y)), vec2(hi.x.max(p.x), hi.y.max(p.y)))
            });
    }

    /// Distance from `p` to the surface `t` seconds from now, if it is less than `near`. `edges`
    /// are those of the arena; `work` goes up by what it took.
    fn touch(
        &self,
        edges: &[Edge],
        p: Vec2,
        t: f32,
        near: f32,
        work: &mut u64,
    ) -> Option<(f32, Vec2)> {
        *work += 1;
        let d = p - self.pos - self.vel * t;
        let limit = self.reach + near;
        if d.dot(d) > limit * limit {
            return None;
        }
        let (s, c) = self.sin_cos;
        let at = vec2(d.x * c + d.y * s, d.y * c - d.x * s);
        let (dist, n) = match &*self.shape {
            Shape::Ball { radius } => (at.length() - radius, at.normalize_or(UP)),
            Shape::Box { half } => box_distance(*half, at),
            Shape::Poly { .. } => {
                let (lo, hi) = self.bounds;
                let beyond = (lo.x - at.x).max(at.x - hi.x).max(lo.y - at.y).max(at.y - hi.y);
                if beyond > near {
                    return None;
                }
                poly_distance(&edges[self.edges.clone()], at, near, work)?
            }
        };
        (dist < near).then(|| (dist, vec2(n.x * c - n.y * s, n.x * s + n.y * c)))
    }
}

/// Lasers count as hazards from a while before they go on. Spinning ones are taken to be where they
/// will be in a moment.
fn beam<'a>(b: &BeamDef, t: f32) -> Option<Solid<'a>> {
    if matches!(b.phase_at(t), BeamPhase::Off(left) if left > BeamDef::WARNING + 0.3) {
        return None;
    }
    let (from, to) = b.ends_at(t + 0.15);
    let shape = Shape::rect(from.distance(to), BeamDef::HALF * 2.0);
    let mut solid = Solid::new(Cow::Owned(shape), from.lerp(to, 0.5), (to - from).angle());
    solid.moving = b.spin != 0.0;
    Some(solid)
}

const UP: Vec2 = vec2(0.0, -1.0);

/// Distance and outward normal in the frame of the box.
fn box_distance(half: Vec2, p: Vec2) -> (f32, Vec2) {
    let sign = vec2(1f32.copysign(p.x), 1f32.copysign(p.y));
    let q = vec2(p.x.abs() - half.x, p.y.abs() - half.y);
    if q.x > 0.0 && q.y > 0.0 {
        let n = q.normalize_or(UP);
        (q.length(), vec2(n.x * sign.x, n.y * sign.y))
    } else if q.x > q.y {
        (q.x, vec2(sign.x, 0.0))
    } else {
        (q.y, vec2(0.0, sign.y))
    }
}

/// The same for a polygon; `None` as soon as it is clear that it is not within `near`.
fn poly_distance(edges: &[Edge], p: Vec2, near: f32, work: &mut u64) -> Option<(f32, Vec2)> {
    // The deepest edge, which is the answer for a point inside. Outside, it is at least as far to
    // the outline as to the line through any edge.
    let mut inside = (f32::MIN, UP);
    for edge in edges {
        *work += 1;
        let depth = (p - edge.from).dot(edge.normal);
        if depth > near {
            return None;
        }
        if depth > inside.0 {
            inside = (depth, edge.normal);
        }
    }
    if inside.0 <= 0.0 {
        return Some(inside);
    }
    *work += 2 * edges.len() as u64;
    let mut outside = (f32::MAX, Vec2::ZERO, UP);
    for edge in edges {
        let k = ((p - edge.from).dot(edge.along) / edge.square).clamp(0.0, 1.0);
        let off = p - (edge.from + edge.along * k);
        let square = off.dot(off);
        if square < outside.0 {
            outside = (square, off, edge.normal);
        }
    }
    let (_, off, normal) = outside;
    Some((off.length(), off.normalize_or(normal)))
}

/// Where a shot went.
pub struct Trace {
    /// Closest the bullet's surface came to the target's, and how long that took.
    pub miss: f32,
    pub time: f32,
}

impl<'a> Arena<'a> {
    /// `props` pairs each prop with its definition.
    pub fn new(
        map: &'a MapInstance,
        tick: Tick,
        closing: f32,
        players: &'a [PlayerState],
        bullets: &'a [BulletState],
        props: impl Iterator<Item = (PropState, &'a PropDef)>,
    ) -> Self {
        let t = map.time_at(tick as f64);
        let mut solids: Vec<Solid> = map
            .def
            .statics
            .iter()
            .map(|s| {
                let mut solid = Solid::scripted(&s.shape, s.pos, s.rot, s.motion, t);
                solid.one_way = s.one_way;
                solid.belt = s.belt;
                solid
            })
            .collect();
        // Chains are too thin and wobbly to stand on or hide behind.
        for (state, def) in props.filter(|(_, d)| d.kind != PropKind::ChainLink) {
            let mut solid = Solid::new(Cow::Borrowed(&def.shape), state.pos.get(), state.rot.get());
            solid.prop = true;
            solids.push(solid);
        }
        let mut hazards: Vec<Solid> = map
            .def
            .hazards
            .iter()
            .map(|h| Solid::scripted(&h.shape, h.pos, h.rot, h.motion, t))
            .chain(map.def.beams.iter().filter_map(|b| beam(b, t)))
            .collect();
        let mut edges = vec![];
        solids.iter_mut().chain(&mut hazards).for_each(|s| s.trace_outline(&mut edges));
        Self {
            map,
            tick,
            closing,
            players,
            bullets,
            solids,
            hazards,
            brief: Brief::default(),
            edges,
            grid: OnceCell::new(),
            work: Cell::new(0),
            allowance: Cell::new(THINKING),
        }
    }

    /// How much work it was so far to answer questions about this arena: about one for every
    /// comparison with a shape or a side of one. It does not depend on the clock, so that bots do
    /// the same on every machine.
    pub fn work(&self) -> u64 {
        self.work.get()
    }
    /// Counts work that is done elsewhere.
    pub(super) fn charge(&self, work: u64) {
        self.work.set(self.work.get() + work);
    }
    /// Whether it has been more than [`THINKING`]. Whoever goes on for longer has to ask in between;
    /// long answers are cut short then, and not to be relied on.
    pub(super) fn spent(&self) -> bool {
        self.work.get() > self.allowance.get()
    }

    /// Something known from an earlier tick, see [`Arena::take_grid`].
    pub fn with_grid(self, grid: Option<Arc<Grid>>) -> Self {
        if let Some(grid) = grid.filter(|g| g.started == self.map.started) {
            let _ = self.grid.set(grid);
        }
        self
    }
    /// What the bots have found out about the map, for use on the next tick: it takes a while.
    pub fn take_grid(&mut self) -> Option<Arc<Grid>> {
        self.grid.take()
    }
    /// The same for all bots. Nobody has to think less because of it.
    pub(super) fn grid(&self) -> Arc<Grid> {
        let build = || {
            let before = self.work();
            let grid = Arc::new(Grid::new(self));
            self.allowance.set(self.allowance.get() + self.work() - before);
            grid
        };
        self.grid.get_or_init(build).clone()
    }

    pub fn with_brief(mut self, brief: Brief) -> Self {
        self.brief = brief;
        self
    }

    /// Leaves out platforms that are gone, and puts those that buttons move where they are. Call it
    /// right after `new`.
    pub fn with_state(
        mut self,
        crumbles: &[CrumbleState],
        plates: &[PlateState],
        bricks: &[BrickState],
    ) -> Self {
        for state in plates {
            let Some(plate) = self.map.def.plates.get(state.index as usize) else { continue };
            let soon = if state.down > 0 { state.open + 12 } else { state.open.saturating_sub(12) };
            for door in &plate.doors {
                let Some(solid) = self.solids.get_mut(door.piece as usize) else { continue };
                let now = plate.shift(door, state.open as f32);
                solid.pos += now;
                solid.vel = (plate.shift(door, soon as f32) - now) * (1.0 / 0.2);
                solid.moving = true;
            }
        }
        let mut index = 0;
        self.solids.retain(|_| {
            index += 1;
            let gone = crumbles.iter().filter(|c| c.gone).map(|c| c.index);
            let broken = bricks.iter().filter(|b| b.hp.is_zero()).map(|b| b.index);
            !gone.chain(broken).any(|i| i as usize == index - 1)
        });
        self
    }

    /// What zones do to a blob at `p`, `t` seconds from now.
    pub fn ambience(&self, p: Vec2, radius: f32, t: f32) -> Ambience {
        if self.map.def.calm() {
            return Ambience { push: Vec2::ZERO, gravity: 1.0, water: 0.0 };
        }
        self.charge(4 * (self.map.def.zones.len() + self.map.def.magnets.len()) as u64);
        self.map.def.ambience(p, radius, self.map.time_at(self.tick as f64) + t)
    }

    pub fn player(&self, id: PlayerId) -> Option<&'a PlayerState> {
        self.players.iter().find(|p| p.id == id)
    }

    /// Nearest solid within `near` of `p`, `t` seconds from now, among those `filter` accepts.
    pub fn nearest(
        &self,
        p: Vec2,
        t: f32,
        near: f32,
        filter: impl Fn(&Solid) -> bool,
    ) -> Option<Touch> {
        let mut best: Option<Touch> = None;
        let mut work = 0;
        for (index, solid) in self.solids.iter().enumerate() {
            let near = best.map_or(near, |b| b.dist);
            let touch = solid.touch(&self.edges, p, t, near, &mut work);
            if let Some((dist, normal)) = touch.filter(|_| filter(solid)) {
                best = Some(Touch { dist, normal, index });
            }
        }
        self.charge(work);
        best
    }

    /// Calls `f` for every solid within `near` of `p`.
    pub fn each_touch(&self, p: Vec2, t: f32, near: f32, mut f: impl FnMut(Touch, &Solid)) {
        let mut work = 0;
        for (index, solid) in self.solids.iter().enumerate() {
            if let Some((dist, normal)) = solid.touch(&self.edges, p, t, near, &mut work) {
                f(Touch { dist, normal, index }, solid);
            }
        }
        self.charge(work);
    }

    /// Whether a circle here would be hurt by a hazard.
    pub fn in_hazard(&self, p: Vec2, t: f32, radius: f32) -> bool {
        let mut work = 0;
        let hurt =
            self.hazards.iter().any(|h| h.touch(&self.edges, p, t, radius, &mut work).is_some());
        self.charge(work);
        hurt
    }

    /// Distance straight down to something to stand on; `None` over a pit or a hazard.
    pub fn floor_below(&self, p: Vec2, radius: f32) -> Option<f32> {
        let mut y = p.y;
        let bottom = self.map.def.half_size.y + self.map.def.kill_margin;
        while y < bottom && !self.spent() {
            let at = vec2(p.x, y);
            if self.in_hazard(at, 0.0, radius * 0.8) {
                return None;
            }
            match self.nearest(at, 0.0, 1.5, |_| true) {
                Some(t) if t.dist < radius * 0.7 => return Some(y - p.y),
                Some(t) => y += (t.dist - radius * 0.6).max(0.1),
                None => y += 1.0,
            }
        }
        None
    }

    /// Whether a bullet of `radius` could travel straight from `a` to `b`.
    pub fn clear(&self, a: Vec2, b: Vec2, radius: f32) -> bool {
        let (total, dir) = (a.distance(b), (b - a).normalize_or(Vec2::ZERO));
        let mut gone = 0.0;
        while gone < total {
            let at = a + dir * gone;
            let gap = self.nearest(at, 0.0, 3.0, |s| !s.one_way).map_or(3.0, |t| t.dist);
            if gap < radius || self.spent() {
                return false;
            }
            gone += (gap - radius).max(0.08);
        }
        true
    }

    /// Follows a bullet, including drop and bounces, and reports how close it gets to `target`
    /// (a circle moving at constant velocity).
    pub fn trace_shot(&self, shot: &Shot, target: Vec2, target_vel: Vec2, radius: f32) -> Trace {
        let (mut pos, mut vel) = (shot.from, Vec2::from_angle(shot.angle) * shot.speed);
        let (mut bounces, mut t) = (shot.bounces, 0.0);
        let mut best = Trace { miss: f32::MAX, time: 0.0 };
        while t < shot.max_time && !self.map.def.is_out(pos) && !self.spent() {
            let to_target = pos.distance(target + target_vel * t) - radius - shot.radius;
            if to_target < best.miss {
                best = Trace { miss: to_target, time: t };
            }
            if to_target <= 0.0 {
                break;
            }
            let wall = self.nearest(pos, t, 3.0, |s| !s.one_way);
            let gap = wall.map_or(3.0, |w| w.dist - shot.radius);
            if let Some(w) = wall.filter(|w| gap <= 0.02 && vel.dot(w.normal) < 0.0) {
                if bounces == 0 || self.solids[w.index].prop {
                    break;
                }
                bounces -= 1;
                vel = vel - w.normal * (2.0 * vel.dot(w.normal));
            }
            let speed = vel.length().max(1.0);
            let dt = (gap.min(to_target).max(0.12) / speed).min(0.05);
            vel.y += shot.gravity * dt;
            vel = vel * (1.0 - shot.drag * dt);
            pos += vel * dt;
            t += dt;
        }
        best
    }

    /// How far outside the safe area of sudden death a point is; 0 when safe or not closing.
    pub fn outside(&self, p: Vec2, ahead: f32) -> f32 {
        if self.closing <= 0.0 {
            return 0.0;
        }
        let safe = self.map.def.safe_half_size((self.closing + ahead).min(1.0));
        (p.x.abs() - safe.x).max(p.y.abs() - safe.y).max(0.0)
    }
}

/// A hypothetical bullet.
pub struct Shot {
    pub from: Vec2,
    pub angle: f32,
    pub speed: f32,
    pub gravity: f32,
    /// Share of speed lost per second.
    pub drag: f32,
    pub radius: f32,
    pub bounces: u8,
    pub max_time: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances() {
        let near = |shape: &Shape, p: Vec2, dist: f32, normal: Vec2| {
            let mut solid = Solid::new(Cow::Borrowed(shape), Vec2::ZERO, 0.0);
            let mut edges = vec![];
            solid.trace_outline(&mut edges);
            let touch = |near: f32| solid.touch(&edges, p, 0.0, near, &mut 0);
            let (d, n) = touch(dist + 0.01).expect("close enough");
            assert!((d - dist).abs() < 1e-4 && n.distance(normal) < 1e-3, "{d} {n:?}");
            assert!(touch(dist - 0.01).is_none());
        };
        let rect = Shape::rect(4.0, 2.0);
        near(&rect, vec2(0.0, -3.0), 2.0, vec2(0.0, -1.0));
        near(&rect, vec2(1.8, 0.0), -0.2, vec2(1.0, 0.0));
        let ccw = vec![vec2(-2.0, -1.0), vec2(2.0, -1.0), vec2(2.0, 1.0), vec2(-2.0, 1.0)];
        let cw = ccw.iter().rev().copied().collect();
        for points in [ccw, cw] {
            let poly = Shape::Poly { points };
            near(&poly, vec2(0.0, -3.0), 2.0, vec2(0.0, -1.0));
            near(&poly, vec2(1.8, 0.0), -0.2, vec2(1.0, 0.0));
            near(&poly, vec2(5.0, 5.0), 5.0, vec2(0.6, 0.8));
        }
    }

    #[test]
    fn shots_bounce_and_stop() {
        let def = MapDef {
            half_size: vec2(16.0, 9.0),
            statics: vec![
                StaticDef::block(0.0, 5.0, 30.0, 1.0),
                StaticDef::block(0.0, 0.0, 1.0, 9.0),
            ],
            ..Default::default()
        };
        let map = MapInstance { started: 0, def };
        let arena = Arena::new(&map, 0, 0.0, &[], &[], std::iter::empty());
        assert!(!arena.clear(vec2(-5.0, 0.0), vec2(5.0, 0.0), 0.1));
        assert!(arena.clear(vec2(-5.0, 0.0), vec2(-1.0, 0.0), 0.1));
        assert!(arena.floor_below(vec2(4.0, 0.0), 0.5).is_some_and(|d| (d - 4.0).abs() < 0.4));
        assert!(arena.floor_below(vec2(15.8, 0.0), 0.5).is_none());
        // Down onto the floor and up again, on the same side of the wall.
        let mut shot = Shot {
            from: vec2(-9.0, 2.0),
            angle: std::f32::consts::FRAC_PI_4,
            speed: 20.0,
            gravity: 0.0,
            drag: 0.0,
            radius: 0.1,
            bounces: 1,
            max_time: 2.0,
        };
        let target = vec2(-4.4, 2.0);
        assert!(arena.trace_shot(&shot, target, Vec2::ZERO, 0.5).miss <= 0.0);
        shot.bounces = 0;
        assert!(arena.trace_shot(&shot, target, Vec2::ZERO, 0.5).miss > 0.5);
    }
}
