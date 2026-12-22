//! Whether a map from somewhere else can be played. The rules here are the only ones: the
//! editor, the import of shared maps, rooms and the server all ask the same functions.

use crate::bots::Arena;
use crate::math::vec2;
use crate::protocol::*;
use crate::sim::{Sim, collider};
use crate::stats::Stats;
use crate::{MAX_PLAYERS, Vec2, ticks};
use std::fmt;
use std::ops::RangeInclusive;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Limits on maps that are not built in.
pub mod limits {
    pub const NAME_CHARS: usize = 32;
    pub const HALF_WIDTH: std::ops::RangeInclusive<f32> = 8.0..=32.0;
    pub const HALF_HEIGHT: std::ops::RangeInclusive<f32> = 5.0..=18.0;
    pub const KILL_MARGIN: std::ops::RangeInclusive<f32> = 0.5..=6.0;
    pub const STATICS: usize = 96;
    pub const PROPS: usize = 64;
    pub const JOINTS: usize = 80;
    pub const BOUNCE_PADS: usize = 16;
    pub const HAZARDS: usize = 24;
    /// One for everybody.
    pub const MIN_SPAWNS: usize = crate::MAX_PLAYERS;
    pub const MAX_SPAWNS: usize = 24;
    /// Between two spawn points, m.
    pub const SPAWN_GAP: f32 = 1.05;
    pub const ZONES: usize = 12;
    pub const PORTALS: usize = 4;
    /// Speed of a conveyor belt in either direction, m/s.
    pub const BELT: f32 = 12.0;
    /// Seconds until a crumbling platform gives way, and until it is back.
    pub const CRUMBLE_DELAY: std::ops::RangeInclusive<f32> = 0.1..=5.0;
    pub const CRUMBLE_GONE: std::ops::RangeInclusive<f32> = 0.5..=20.0;
    /// Acceleration by wind, m/s^2. Gravity is 28.
    pub const WIND: f32 = 90.0;
    /// Seconds of a cycle of gusts, unless it is 0.
    pub const GUST: std::ops::RangeInclusive<f32> = 1.0..=20.0;
    /// Factor on gravity.
    pub const GRAVITY: std::ops::RangeInclusive<f32> = -1.5..=2.0;
    /// Half the width of a portal, m, and the least distance between its ends.
    pub const PORTAL_HALF: std::ops::RangeInclusive<f32> = 0.7..=3.0;
    pub const PORTAL_GAP: f32 = 2.0;
    pub const CANNONS: usize = 8;
    /// Seconds between shots, swing to either side in radians, and speed, m/s.
    pub const CANNON_PERIOD: std::ops::RangeInclusive<f32> = 0.8..=6.0;
    pub const CANNON_SWING: std::ops::RangeInclusive<f32> = 0.0..=1.6;
    pub const CANNON_POWER: std::ops::RangeInclusive<f32> = 8.0..=36.0;
    pub const BEAMS: usize = 12;
    pub const BEAM_LENGTH: std::ops::RangeInclusive<f32> = 0.5..=48.0;
    /// Seconds on, and off unless it is always on. The latter leaves room for the warning.
    pub const BEAM_ON: std::ops::RangeInclusive<f32> = 0.3..=20.0;
    pub const BEAM_OFF: std::ops::RangeInclusive<f32> = 1.0..=20.0;
    /// Either way, rad/s.
    pub const BEAM_SPIN: f32 = 2.0;
    pub const BEAM_DAMAGE: std::ops::RangeInclusive<f32> = 1.0..=200.0;
    pub const MAGNETS: usize = 6;
    pub const MAGNET_RADIUS: std::ops::RangeInclusive<f32> = 1.0..=12.0;
    /// Either way, m/s^2.
    pub const MAGNET_PULL: std::ops::RangeInclusive<f32> = 4.0..=45.0;
    /// Seconds between changes, unless it is 0.
    pub const MAGNET_FLIP: std::ops::RangeInclusive<f32> = 1.0..=20.0;
    pub const PLATES: usize = 8;
    pub const PLATE_HOLD: std::ops::RangeInclusive<f32> = 0.0..=15.0;
    pub const PLATE_TRAVEL: std::ops::RangeInclusive<f32> = 0.2..=5.0;
    /// Platforms per button.
    pub const DOORS: usize = 6;
    /// Most that they do on their way, m/s.
    pub const DOOR_SPEED: f32 = 16.0;
    pub const BRICK_HP: std::ops::RangeInclusive<f32> = 1.0..=2000.0;
    /// Seconds until a broken block is back, unless it is 0.
    pub const BRICK_BACK: std::ops::RangeInclusive<f32> = 1.0..=30.0;
    pub const POLY_POINTS: usize = 12;
    /// Postcard, uncompressed.
    pub const ENCODED_BYTES: usize = 8 * 1024;
}
use limits::*;

/// Things may stick out of the arena by this much.
const OVERHANG: f32 = 6.0;
/// Room a blob needs around a spawn point.
const SPAWN_RADIUS: f32 = 0.48;
/// Simulated time of the trial run, and the most work a tick may be on average, as counted by
/// [`Sim::workload`]. Not a time, or it would depend on how busy the server is whether a map is
/// good. A thousand things take a server about 2 ms.
const TRIAL_TICKS: u32 = ticks(6.0);
const TRIAL_WORK: usize = 2000;

/// What an error is about, so that an editor can point at it. Indices are into the lists of
/// [`MapDef`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapPart {
    /// The map as a whole.
    Map,
    Static(usize),
    Prop(usize),
    Joint(usize),
    BouncePad(usize),
    Hazard(usize),
    Spawn(usize),
    Zone(usize),
    Portal(usize),
    Cannon(usize),
    Beam(usize),
    Magnet(usize),
    Plate(usize),
}

/// Displays as e.g. "prop 3: the density must be between 0.1 and 10". Counts from 1 there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapError {
    pub part: MapPart,
    pub problem: String,
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (what, i) = match self.part {
            MapPart::Map => return f.write_str(&self.problem),
            MapPart::Static(i) => ("platform", i),
            MapPart::Prop(i) => ("prop", i),
            MapPart::Joint(i) => ("joint", i),
            MapPart::BouncePad(i) => ("bounce pad", i),
            MapPart::Hazard(i) => ("hazard", i),
            MapPart::Spawn(i) => ("spawn point", i),
            MapPart::Zone(i) => ("zone", i),
            MapPart::Portal(i) => ("portal", i),
            MapPart::Cannon(i) => ("cannon", i),
            MapPart::Beam(i) => ("laser", i),
            MapPart::Magnet(i) => ("magnet", i),
            MapPart::Plate(i) => ("button", i),
        };
        write!(f, "{what} {}: {}", i + 1, self.problem)
    }
}
impl std::error::Error for MapError {}

type Check = Result<(), String>;

fn within(what: &str, v: f32, range: RangeInclusive<f32>) -> Check {
    if range.contains(&v) {
        return Ok(()); // never for NaN
    }
    Err(format!("the {what} must be between {} and {}", range.start(), range.end()))
}
fn at_most(what: &str, n: usize, max: usize) -> Check {
    if n <= max { Ok(()) } else { Err(format!("too many {what}: {n}, at most {max}")) }
}
fn place(def: &MapDef, p: Vec2) -> Check {
    let edge = def.half_size + vec2(OVERHANG, OVERHANG);
    // Written so that NaN fails.
    if p.x.abs() <= edge.x && p.y.abs() <= edge.y {
        Ok(())
    } else {
        Err("it is outside of the arena".into())
    }
}
fn angle(v: f32) -> Check {
    if v.abs() <= 100.0 { Ok(()) } else { Err("the rotation makes no sense".into()) }
}

/// Checks sizes; `lo` and `hi` are the least and greatest half extent.
fn shape(s: &Shape, lo: f32, hi: f32) -> Check {
    match s {
        Shape::Ball { radius } => within("radius", *radius, lo..=hi),
        Shape::Box { half } => {
            within("width", half.x * 2.0, lo * 2.0..=hi * 2.0)?;
            within("height", half.y * 2.0, lo * 2.0..=hi * 2.0)
        }
        Shape::Poly { points } => {
            if !(3..=POLY_POINTS).contains(&points.len()) {
                return Err(format!("a shape needs 3 to {POLY_POINTS} corners"));
            }
            // Written so that NaN fails.
            if !points.iter().all(|p| p.x.abs() <= hi && p.y.abs() <= hi) {
                return Err(format!("a corner is more than {hi} m from the centre"));
            }
            let n = points.len();
            let turn = |i: usize| {
                let (a, b, c) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
                let (e, f) = (b - a, c - b);
                e.x * f.y - e.y * f.x
            };
            let area: f32 = (1..n - 1)
                .map(|i| {
                    let (e, f) = (points[i] - points[0], points[i + 1] - points[0]);
                    (e.x * f.y - e.y * f.x) / 2.0
                })
                .sum();
            if area.abs() < lo * lo {
                return Err("the shape is too thin".into());
            }
            if (0..n).any(|i| turn(i) * area.signum() < -1e-3)
                || (0..n).any(|i| points[i].distance(points[(i + 1) % n]) < 0.02)
            {
                return Err("the outline must be convex, without repeated corners".into());
            }
            // Going around more than once would pass the test above.
            let span = |f: fn(&Vec2) -> f32| {
                let (lo, hi) = points
                    .iter()
                    .map(f)
                    .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
                hi - lo
            };
            if area.abs() > span(|p| p.x) * span(|p| p.y) * 1.01 {
                return Err("the outline crosses itself".into());
            }
            Ok(())
        }
    }?;
    if collider(s).is_none() { Err("the shape is degenerate".into()) } else { Ok(()) }
}

fn motion(def: &MapDef, m: &MotionDef) -> Check {
    if !(m.offset.x.abs() <= def.half_size.x * 2.0 && m.offset.y.abs() <= def.half_size.y * 2.0) {
        return Err("it moves too far".into());
    }
    if m.period != 0.0 {
        within("period", m.period, 0.5..=120.0)?;
        if m.offset.length() * std::f32::consts::PI / m.period > 16.0 {
            return Err("it moves too fast".into());
        }
    }
    within("phase", m.phase, 0.0..=1.0)?;
    within("spin", m.spin, -12.0..=12.0)
}

/// Whether a map keeps to the rules. Takes microseconds to a millisecond, so an editor may call
/// it on every change. Before a map is played, [`validate_fully`] has a closer look.
pub fn validate(def: &MapDef) -> Result<(), MapError> {
    match inspect(def, 1).into_iter().next() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Everything that is wrong with a map, for an editor to list: at most one entry per element, and
/// not more than [`MAX_PROBLEMS`]. Empty exactly if [`validate`] is content; the first one is what
/// that reports.
pub fn problems(def: &MapDef) -> Vec<MapError> {
    inspect(def, MAX_PROBLEMS)
}
pub const MAX_PROBLEMS: usize = 100;

/// What has been found so far. Methods return `None` once that is enough.
struct Findings {
    errors: Vec<MapError>,
    limit: usize,
}

impl Findings {
    fn note(&mut self, part: MapPart, check: Check) -> Option<()> {
        if let Err(problem) = check {
            self.errors.push(MapError { part, problem });
        }
        (self.errors.len() < self.limit).then_some(())
    }
}

fn inspect(def: &MapDef, limit: usize) -> Vec<MapError> {
    let mut found = Findings { errors: vec![], limit };
    let _ = look_for_problems(def, &mut found);
    found.errors
}

fn look_for_problems(def: &MapDef, found: &mut Findings) -> Option<()> {
    let name = def.name.trim();
    let named = || {
        if name.is_empty() || name.len() != def.name.len() {
            return Err("the map needs a name, without spaces around it".into());
        }
        at_most("letters in the name", name.chars().count(), NAME_CHARS)?;
        if name.chars().any(|c| c.is_control() || crate::protocol::invisible(c)) {
            return Err("the name contains invisible characters".into());
        }
        Ok(())
    };
    let map = MapPart::Map;
    found.note(map, named())?;
    found.note(map, within("width of the arena", def.half_size.x * 2.0, doubled(HALF_WIDTH)))?;
    found.note(map, within("height of the arena", def.half_size.y * 2.0, doubled(HALF_HEIGHT)))?;
    found.note(map, within("margin around the arena", def.kill_margin, KILL_MARGIN))?;
    for (what, n, max) in [
        ("platforms", def.statics.len(), STATICS),
        ("props", def.props.len(), PROPS),
        ("joints", def.joints.len(), JOINTS),
        ("bounce pads", def.bounce_pads.len(), BOUNCE_PADS),
        ("hazards", def.hazards.len(), HAZARDS),
        ("spawn points", def.spawns.len(), MAX_SPAWNS),
        ("zones", def.zones.len(), ZONES),
        ("portals", def.portals.len(), PORTALS),
        ("cannons", def.cannons.len(), CANNONS),
        ("lasers", def.beams.len(), BEAMS),
        ("magnets", def.magnets.len(), MAGNETS),
        ("buttons", def.plates.len(), PLATES),
    ] {
        found.note(map, at_most(what, n, max))?;
    }
    if def.spawns.len() < MIN_SPAWNS {
        let n = def.spawns.len();
        found.note(map, Err(format!("not enough spawn points: {n}, at least {MIN_SPAWNS}")))?;
    }

    // Whether one can tell what is where.
    let mut sound = true;
    let widest = def.half_size.x.max(def.half_size.y) + OVERHANG;
    for (i, s) in def.statics.iter().enumerate() {
        let body = shape(&s.shape, 0.05, widest)
            .and_then(|_| place(def, s.pos))
            .and_then(|_| angle(s.rot));
        sound &= body.is_ok();
        let check = || {
            body?;
            within("speed of the belt", s.belt, -BELT..=BELT)?;
            if let Some(c) = s.crumble {
                within("time until it crumbles", c.delay, CRUMBLE_DELAY)?;
                within("time until it is back", c.gone, CRUMBLE_GONE)?;
            }
            if let Some(b) = s.brick {
                within("health", b.hp, BRICK_HP)?;
                or_never("time until it is back", b.back, BRICK_BACK)?;
                if s.motion.is_some() || s.crumble.is_some() {
                    return Err("breakable blocks can neither move nor crumble".into());
                }
            }
            s.motion.as_ref().map_or(Ok(()), |m| motion(def, m))
        };
        found.note(MapPart::Static(i), check())?;
    }
    for (i, p) in def.props.iter().enumerate() {
        let body =
            shape(&p.shape, 0.05, 8.0).and_then(|_| place(def, p.pos)).and_then(|_| angle(p.rot));
        sound &= body.is_ok();
        let check = || {
            body?;
            within("density", p.density, 0.1..=10.0)?;
            p.hp.map_or(Ok(()), |hp| within("health", hp, 1.0..=5000.0))
        };
        found.note(MapPart::Prop(i), check())?;
    }
    for (i, j) in def.joints.iter().enumerate() {
        found.note(MapPart::Joint(i), joint(def, j))?;
    }
    for (i, p) in def.bounce_pads.iter().enumerate() {
        let check = || {
            place(def, p.pos)?;
            angle(p.rot)?;
            within("width", p.half.x * 2.0, 0.1..=12.0)?;
            within("height", p.half.y * 2.0, 0.1..=12.0)?;
            // Also for infinities, whose length is not in the range either.
            within("launch speed", p.launch.length(), 4.0..=40.0)
        };
        found.note(MapPart::BouncePad(i), check())?;
    }
    for (i, h) in def.hazards.iter().enumerate() {
        let body = shape(&h.shape, 0.05, widest)
            .and_then(|_| place(def, h.pos))
            .and_then(|_| angle(h.rot));
        sound &= body.is_ok();
        let check = || {
            body?;
            within("damage", h.damage_per_second, 0.0..=1000.0)?;
            within("knockback", h.knockback, 0.0..=30.0)?;
            h.motion.as_ref().map_or(Ok(()), |m| motion(def, m))
        };
        found.note(MapPart::Hazard(i), check())?;
    }
    for (i, z) in def.zones.iter().enumerate() {
        found.note(MapPart::Zone(i), zone(def, z))?;
    }
    for (i, p) in def.portals.iter().enumerate() {
        let check = || {
            within("half width", p.half, PORTAL_HALF)?;
            for end in &p.ends {
                place(def, end.pos)?;
                angle(end.facing)?;
            }
            if p.ends[0].pos.distance(p.ends[1].pos) < PORTAL_GAP {
                return Err("its ends are too close together".into());
            }
            Ok(())
        };
        found.note(MapPart::Portal(i), check())?;
    }
    for (i, c) in def.cannons.iter().enumerate() {
        let check = || {
            place(def, c.pos)?;
            angle(c.facing)?;
            within("swing", c.swing, CANNON_SWING)?;
            within("time between shots", c.period, CANNON_PERIOD)?;
            within("phase", c.phase, 0.0..=1.0)?;
            within("power", c.power, CANNON_POWER)
        };
        found.note(MapPart::Cannon(i), check())?;
    }
    for (i, b) in def.beams.iter().enumerate() {
        let check = || {
            place(def, b.from)?;
            place(def, b.to)?;
            within("length", b.from.distance(b.to), BEAM_LENGTH)?;
            within("time it is on", b.on, BEAM_ON)?;
            or_never("time it is off", b.off, BEAM_OFF)?;
            within("phase", b.phase, 0.0..=1.0)?;
            within("spin", b.spin, -BEAM_SPIN..=BEAM_SPIN)?;
            within("damage", b.damage, BEAM_DAMAGE)
        };
        found.note(MapPart::Beam(i), check())?;
    }
    for (i, m) in def.magnets.iter().enumerate() {
        let check = || {
            place(def, m.pos)?;
            within("radius", m.radius, MAGNET_RADIUS)?;
            within("strength", m.pull.abs(), MAGNET_PULL)?;
            or_never("time between changes", m.flip, MAGNET_FLIP)?;
            within("phase", m.phase, 0.0..=1.0)
        };
        found.note(MapPart::Magnet(i), check())?;
    }
    for i in 0..def.plates.len() {
        found.note(MapPart::Plate(i), plate(def, i))?;
    }
    spawns(def, sound, found)?;
    let size = encode(def).len();
    if size > ENCODED_BYTES {
        let problem = format!("the map is too big: {size} bytes, at most {ENCODED_BYTES}");
        found.note(map, Err(problem))?;
    }
    Some(())
}

/// Like [`within`], but 0 is fine as well.
fn or_never(what: &str, v: f32, range: RangeInclusive<f32>) -> Check {
    if v == 0.0 { Ok(()) } else { within(what, v, range) }
}

fn plate(def: &MapDef, index: usize) -> Check {
    let p = &def.plates[index];
    place(def, p.pos)?;
    angle(p.rot)?;
    within("width", p.half.x * 2.0, 0.1..=6.0)?;
    within("height", p.half.y * 2.0, 0.1..=6.0)?;
    within("time it stays down", p.hold, PLATE_HOLD)?;
    within("time its platforms take", p.travel, PLATE_TRAVEL)?;
    at_most("platforms on one button", p.doors.len(), DOORS)?;
    if p.doors.is_empty() {
        return Err("it does nothing".into());
    }
    let others = def.plates[..index].iter().flat_map(|p| &p.doors);
    let mut taken: Vec<u16> = others.map(|d| d.piece).collect();
    for d in &p.doors {
        let n = d.piece as usize + 1;
        let Some(s) = def.statics.get(d.piece as usize) else {
            return Err(format!("there is no platform {n}"));
        };
        if taken.contains(&d.piece) {
            return Err(format!("another button already moves platform {n}"));
        }
        taken.push(d.piece);
        if s.motion.is_some() || s.crumble.is_some() || s.brick.is_some() {
            return Err(format!("platform {n} moves, crumbles or breaks by itself"));
        }
        place(def, s.pos + d.offset)?;
        // Halfway it is one and a half times as fast as on average.
        if d.offset.length() * 1.5 / p.travel > DOOR_SPEED {
            return Err(format!("platform {n} moves too fast"));
        }
    }
    Ok(())
}

fn doubled(r: RangeInclusive<f32>) -> RangeInclusive<f32> {
    r.start() * 2.0..=r.end() * 2.0
}

fn zone(def: &MapDef, z: &ZoneDef) -> Check {
    place(def, z.pos)?;
    let widest = (def.half_size.x.max(def.half_size.y) + OVERHANG) * 2.0;
    within("width", z.half.x * 2.0, 0.1..=widest)?;
    within("height", z.half.y * 2.0, 0.1..=widest)?;
    match z.kind {
        ZoneKind::Wind { push, gust } => {
            within("strength of the wind", push.length(), 0.0..=WIND)?;
            if gust == 0.0 { Ok(()) } else { within("time between gusts", gust, GUST) }
        }
        ZoneKind::Gravity { scale } => within("gravity", scale, GRAVITY),
        ZoneKind::Water => Ok(()),
    }
}

fn joint(def: &MapDef, j: &JointDef) -> Check {
    let mut bodies = vec![];
    for (body, anchor) in [(j.a, j.anchor_a), (j.b, j.anchor_b)] {
        match body {
            BodyRef::World => place(def, anchor)?,
            BodyRef::Prop(i) if (i as usize) < def.props.len() => {
                if !(anchor.x.abs() <= 12.0 && anchor.y.abs() <= 12.0) {
                    return Err("it is attached too far from the prop".into());
                }
                bodies.push(i);
            }
            BodyRef::Prop(i) => return Err(format!("there is no prop {}", i as usize + 1)),
        }
    }
    match bodies[..] {
        [] => return Err("it holds nothing".into()),
        [a, b] if a == b => return Err("it ties a prop to itself".into()),
        _ => {}
    }
    // Where the anchors are at the start. Far apart, the solver would tear at them.
    let at = |body, anchor: Vec2| match body {
        BodyRef::World => anchor,
        BodyRef::Prop(i) => {
            let p = &def.props[i as usize];
            p.pos + anchor.rotated(p.rot)
        }
    };
    let gap = at(j.a, j.anchor_a).distance(at(j.b, j.anchor_b));
    match j.kind {
        JointKind::Hinge { limits, motor } => {
            if let Some((lo, hi)) = limits
                && !(lo <= hi && lo.abs() <= 10.0 && hi.abs() <= 10.0)
            {
                return Err("the limits of the hinge make no sense".into());
            }
            if let Some(m) = motor {
                within("motor speed", m.speed, -12.0..=12.0)?;
                within("torque", m.max_torque, 0.0..=5000.0)?;
            }
            if gap > 0.5 {
                return Err("the two sides of the hinge are too far apart".into());
            }
        }
        JointKind::Rope { length } => {
            within("length of the rope", length, 0.1..=60.0)?;
            if gap > length + 0.5 {
                return Err("the rope is too short".into());
            }
        }
        JointKind::Weld if gap > 0.5 => return Err("the welded points are too far apart".into()),
        JointKind::Weld => {}
    }
    Ok(())
}

/// `sound`: all shapes and positions make sense.
fn spawns(def: &MapDef, sound: bool, found: &mut Findings) -> Option<()> {
    let map = MapInstance { started: 0, def: def.clone() };
    let props = def.props.iter().enumerate().map(|(i, p)| {
        let state = PropState {
            id: i as PropId,
            pos: p.pos.into(),
            rot: p.rot.into(),
            ..Default::default()
        };
        (state, p)
    });
    let arena = sound.then(|| Arena::new(&map, 0, 0.0, &[], &[], props));
    for (i, &at) in def.spawns.iter().enumerate() {
        let check = || {
            if !(at.x.abs() <= def.half_size.x && at.y.abs() <= def.half_size.y) {
                return Err("it is outside of the arena".into());
            }
            if def.spawns[..i].iter().any(|b| b.distance(at) < SPAWN_GAP) {
                return Err("it is too close to another one".into());
            }
            let Some(arena) = &arena else { return Ok(()) };
            if arena.nearest(at, 0.0, SPAWN_RADIUS, |s| !s.one_way).is_some() {
                return Err("it is inside something".into());
            }
            if arena.in_hazard(at, 0.0, SPAWN_RADIUS) {
                return Err("it is in a hazard".into());
            }
            Ok(())
        };
        found.note(MapPart::Spawn(i), check())?;
    }
    Some(())
}

/// [`validate`], followed by a trial run: nobody dies right after spawning, everything stays
/// finite and bounded while eight blobs run amok, and it is not too much work. Takes about a tenth
/// of a second, and a second and a half at worst. The answer for a map is always the same.
pub fn validate_fully(def: &MapDef) -> Result<(), MapError> {
    validate(def)?;
    catch_unwind(AssertUnwindSafe(|| trial(def, TRIAL_WORK))).map(|r| r.map(|_| ())).unwrap_or_else(
        |_| {
            let problem = "the physics cannot handle this map".into();
            Err(MapError { part: MapPart::Map, problem })
        },
    )
}

/// Returns how much work it was per tick, which must not be more than `limit`.
fn trial(def: &MapDef, limit: usize) -> Result<usize, MapError> {
    let error = |part, problem: &str| Err(MapError { part, problem: problem.into() });
    // One blob per spawn point, doing nothing.
    let mut sim = Sim::new(def.clone(), 1);
    for (i, &at) in def.spawns.iter().enumerate() {
        sim.add_blob(i as PlayerId, Stats::default());
        sim.spawn_blob(i as PlayerId, at, 0, SpawnKind::RoundStart);
    }
    (0..ticks(1.0)).for_each(|_| sim.step());
    if let Some(dead) = sim.player_states().iter().find(|p| !p.alive()) {
        let problem = "whoever starts there falls out or dies at once";
        return error(MapPart::Spawn(dead.id as usize), problem);
    }

    let mut sim = Sim::new(def.clone(), 7);
    for id in 0..MAX_PLAYERS as PlayerId {
        sim.add_blob(id, Stats::default());
    }
    let mut work = 0;
    for tick in 1..=TRIAL_TICKS {
        for id in 0..MAX_PLAYERS as u32 {
            let phase = tick / 25 + id * 5;
            let axis = [1.0, 0.4, -1.0, -0.6, 0.0][(phase % 5) as usize];
            let mut buttons = Buttons::empty();
            buttons.set(Buttons::JUMP, (tick + id * 9) % 45 < 3);
            buttons.set(Buttons::FIRE, phase.is_multiple_of(3));
            buttons.set(Buttons::PULSE, tick % 97 == id);
            let aim = Vec2::from_angle(tick as f32 * 0.05 + id as f32) * 9.0;
            let who = id as PlayerId;
            sim.set_input(who, InputFrame::new(tick, axis, aim, buttons));
            if !sim.blobs()[&who].alive() {
                let at = def.spawns[(tick + id) as usize % def.spawns.len()];
                sim.spawn_blob(who, at, 30, SpawnKind::Respawn);
            }
        }
        sim.step();
        sim.drain_events();
        let far = def.half_size.length() * 3.0 + 40.0;
        // Written so that NaN fails.
        let sane = |p: Option<Vec2>| p.is_some_and(|p| p.length() < far);
        let blobs = sim.blobs().keys().all(|&id| sane(sim.blob_pos(id)));
        if !blobs || !sim.props().keys().all(|&id| sane(sim.prop_pos(id))) {
            return error(MapPart::Map, "things fly apart in this map");
        }
        work += sim.workload();
        if work > limit * TRIAL_TICKS as usize {
            return error(MapPart::Map, "the map is too much work for the physics");
        }
    }
    Ok(work / TRIAL_TICKS as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// With `TIMED=1` in the environment, on an idle machine, it has to be quick as well.
    #[test]
    fn trials_count_work_and_not_time() {
        for map in crate::maps::all() {
            let start = Instant::now();
            let work = trial(&map, TRIAL_WORK).unwrap();
            let millis = start.elapsed().as_millis();
            println!("{}: {work} things per tick, {millis} ms", map.name);
            assert!(work > 10 && work < TRIAL_WORK / 10, "{}: {work} things per tick", map.name);
            if std::env::var_os("TIMED").is_some() {
                assert!(millis < 1500, "{}: {millis} ms", map.name);
            }
        }
    }

    #[test]
    fn too_much_work_is_refused() {
        let maps = crate::maps::all();
        let map = maps.iter().find(|m| m.name == "Cold Storage").expect("full of things");
        let work = trial(map, usize::MAX / 1000).unwrap();
        assert_eq!(trial(map, work + 1), Ok(work));
        let why = trial(map, work - 1).unwrap_err();
        assert!(why.problem.contains("too much work"), "{why:?}");
    }

    #[test]
    fn all_problems_are_listed() {
        let mut map = crate::maps::all().remove(0);
        assert_eq!(problems(&map), vec![]);
        map.statics[2].pos.x = f32::NAN;
        map.props[1].density = 99.0;
        map.props[3].density = -1.0;
        map.spawns[4] = map.spawns[3];
        map.name.clear();
        let parts: Vec<MapPart> = problems(&map).into_iter().map(|p| p.part).collect();
        let (prop, spawn) = (MapPart::Prop, MapPart::Spawn(4));
        assert_eq!(parts, vec![MapPart::Map, MapPart::Static(2), prop(1), prop(3), spawn]);
        assert_eq!(validate(&map).unwrap_err(), problems(&map)[0]);
        map.spawns = vec![Vec2::ZERO; 500];
        assert_eq!(problems(&map).len(), MAX_PROBLEMS);
    }
}
