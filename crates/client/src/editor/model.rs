//! What can be done to a map, free of Godot types: elements by reference, where they are, moving
//! and turning them, taking parts of a map out and putting them in, mirror images. Joints keep up
//! with the props they hold.

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tumblefire_core::Vec2;
use tumblefire_core::maps::{MapPart, limits};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;

/// One thing on a map, by its place in the lists of [`MapDef`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    Static(usize),
    Prop(usize),
    Joint(usize),
    Pad(usize),
    Hazard(usize),
    Spawn(usize),
    Zone(usize),
    /// Portal, and which of its two ends.
    End(usize, usize),
    Cannon(usize),
    Beam(usize),
    Magnet(usize),
    /// A button.
    Plate(usize),
}

pub type Selection = BTreeSet<Item>;

/// Smallest side of anything that is drawn out with the mouse.
pub const MIN_SIZE: f32 = 0.2;
/// How exactly mirror images have to match.
const SAME: f32 = 0.06;
/// Radius of a blob.
pub const BLOB: f32 = 0.5;
/// Of a magnet itself, as opposed to its reach.
const MAGNET: f32 = 0.6;

/// What an error report is about. Nothing for the map as a whole.
pub fn items_of(part: MapPart) -> Selection {
    match part {
        MapPart::Map => Selection::new(),
        MapPart::Static(i) => [Item::Static(i)].into(),
        MapPart::Prop(i) => [Item::Prop(i)].into(),
        MapPart::Joint(i) => [Item::Joint(i)].into(),
        MapPart::BouncePad(i) => [Item::Pad(i)].into(),
        MapPart::Hazard(i) => [Item::Hazard(i)].into(),
        MapPart::Spawn(i) => [Item::Spawn(i)].into(),
        MapPart::Zone(i) => [Item::Zone(i)].into(),
        MapPart::Portal(i) => [Item::End(i, 0), Item::End(i, 1)].into(),
        MapPart::Cannon(i) => [Item::Cannon(i)].into(),
        MapPart::Beam(i) => [Item::Beam(i)].into(),
        MapPart::Magnet(i) => [Item::Magnet(i)].into(),
        MapPart::Plate(i) => [Item::Plate(i)].into(),
    }
}

/// Everything on the map, zones first and spawn points last.
pub fn all(map: &MapDef) -> Vec<Item> {
    let mut out = vec![];
    out.extend((0..map.zones.len()).map(Item::Zone));
    out.extend((0..map.statics.len()).map(Item::Static));
    out.extend((0..map.hazards.len()).map(Item::Hazard));
    out.extend((0..map.props.len()).map(Item::Prop));
    out.extend((0..map.bounce_pads.len()).map(Item::Pad));
    out.extend((0..map.portals.len()).flat_map(|i| [Item::End(i, 0), Item::End(i, 1)]));
    out.extend((0..map.cannons.len()).map(Item::Cannon));
    out.extend((0..map.beams.len()).map(Item::Beam));
    out.extend((0..map.magnets.len()).map(Item::Magnet));
    out.extend((0..map.plates.len()).map(Item::Plate));
    out.extend((0..map.joints.len()).map(Item::Joint));
    out.extend((0..map.spawns.len()).map(Item::Spawn));
    out
}

pub fn exists(map: &MapDef, item: Item) -> bool {
    match item {
        Item::Static(i) => i < map.statics.len(),
        Item::Prop(i) => i < map.props.len(),
        Item::Joint(i) => i < map.joints.len(),
        Item::Pad(i) => i < map.bounce_pads.len(),
        Item::Hazard(i) => i < map.hazards.len(),
        Item::Spawn(i) => i < map.spawns.len(),
        Item::Zone(i) => i < map.zones.len(),
        Item::End(i, end) => i < map.portals.len() && end < 2,
        Item::Cannon(i) => i < map.cannons.len(),
        Item::Beam(i) => i < map.beams.len(),
        Item::Magnet(i) => i < map.magnets.len(),
        Item::Plate(i) => i < map.plates.len(),
    }
}

// ---------------------------------------------------------------- where things are

/// A point given in the space of a body, in the world.
pub fn to_world(map: &MapDef, body: BodyRef, local: Vec2) -> Vec2 {
    match body {
        BodyRef::Prop(i) => match map.props.get(i as usize) {
            Some(p) => p.pos + local.rotated(p.rot),
            None => local,
        },
        BodyRef::World => local,
    }
}
pub fn to_local(map: &MapDef, body: BodyRef, world: Vec2) -> Vec2 {
    match body {
        BodyRef::Prop(i) => match map.props.get(i as usize) {
            Some(p) => (world - p.pos).rotated(-p.rot),
            None => world,
        },
        BodyRef::World => world,
    }
}

/// Both ends of a joint in the world.
pub fn anchors(map: &MapDef, joint: usize) -> (Vec2, Vec2) {
    let j = &map.joints[joint];
    (to_world(map, j.a, j.anchor_a), to_world(map, j.b, j.anchor_b))
}

/// Position and rotation.
pub fn pose(map: &MapDef, item: Item) -> (Vec2, f32) {
    match item {
        Item::Static(i) => (map.statics[i].pos, map.statics[i].rot),
        Item::Prop(i) => (map.props[i].pos, map.props[i].rot),
        Item::Joint(i) => {
            let (a, b) = anchors(map, i);
            (a.lerp(b, 0.5), 0.0)
        }
        Item::Pad(i) => (map.bounce_pads[i].pos, map.bounce_pads[i].rot),
        Item::Hazard(i) => (map.hazards[i].pos, map.hazards[i].rot),
        Item::Spawn(i) => (map.spawns[i], 0.0),
        Item::Zone(i) => (map.zones[i].pos, 0.0),
        Item::End(i, end) => (map.portals[i].ends[end].pos, map.portals[i].ends[end].facing),
        Item::Cannon(i) => (map.cannons[i].pos, map.cannons[i].facing),
        Item::Beam(i) => {
            let b = &map.beams[i];
            (b.from.lerp(b.to, 0.5), (b.to - b.from).angle())
        }
        Item::Magnet(i) => (map.magnets[i].pos, 0.0),
        Item::Plate(i) => (map.plates[i].pos, map.plates[i].rot),
    }
}

/// The button that moves a platform, and which of its platforms that is.
pub fn door_of(map: &MapDef, platform: usize) -> Option<(usize, usize)> {
    map.plates
        .iter()
        .enumerate()
        .find_map(|(i, p)| Some((i, p.doors.iter().position(|d| d.piece as usize == platform)?)))
}

/// Gives platforms the time they need to get where they are to go.
fn fit_travel(map: &mut MapDef) {
    for p in &mut map.plates {
        let far = p.doors.iter().map(|d| d.offset.length()).fold(0.0, f32::max);
        // A little more, for rounding.
        let least = (far * 1.5 / limits::DOOR_SPEED * 1.001).min(*limits::PLATE_TRAVEL.end());
        p.travel = p.travel.max(least);
    }
}

pub fn shape(map: &MapDef, item: Item) -> Option<&Shape> {
    match item {
        Item::Static(i) => Some(&map.statics[i].shape),
        Item::Prop(i) => Some(&map.props[i].shape),
        Item::Hazard(i) => Some(&map.hazards[i].shape),
        _ => None,
    }
}

/// Outline of a shape in its own space.
pub fn shape_points(shape: &Shape) -> Vec<Vec2> {
    match shape {
        Shape::Ball { radius } => {
            (0..24).map(|i| Vec2::from_angle(i as f32 / 24.0 * TAU) * *radius).collect()
        }
        Shape::Box { half } => corners(*half),
        Shape::Poly { points } => points.clone(),
    }
}

fn corners(half: Vec2) -> Vec<Vec2> {
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, y)| vec2(half.x * x, half.y * y))
        .to_vec()
}

/// Half extents of what an item covers in its own space, before it is turned.
pub fn half_size(map: &MapDef, item: Item) -> Vec2 {
    let of = |points: &[Vec2]| {
        let (lo, hi) = bounds(points);
        (hi - lo) * 0.5
    };
    match item {
        Item::Pad(i) => map.bounce_pads[i].half,
        Item::Zone(i) => map.zones[i].half,
        Item::Spawn(_) => vec2(BLOB, BLOB),
        Item::Joint(_) => vec2(0.0, 0.0),
        // Its opening is across the direction it faces.
        Item::End(i, _) => vec2(0.25, map.portals[i].half),
        Item::Cannon(_) => vec2(CannonDef::REACH, CannonDef::REACH),
        Item::Beam(i) => {
            let b = &map.beams[i];
            vec2(b.from.distance(b.to) / 2.0, BeamDef::HALF)
        }
        Item::Magnet(_) => vec2(MAGNET, MAGNET),
        Item::Plate(i) => map.plates[i].half,
        _ => shape(map, item).map_or(Vec2::ZERO, |s| of(&shape_points(s))),
    }
}

/// Outline in the world. Joints are the line between their ends.
pub fn outline(map: &MapDef, item: Item) -> Vec<Vec2> {
    let (pos, rot) = pose(map, item);
    let local = match item {
        Item::Joint(i) => {
            let (a, b) = anchors(map, i);
            return vec![a, b];
        }
        Item::Spawn(_) => shape_points(&Shape::Ball { radius: BLOB }),
        Item::Cannon(_) => shape_points(&Shape::Ball { radius: CannonDef::REACH }),
        Item::Magnet(_) => shape_points(&Shape::Ball { radius: MAGNET }),
        Item::Pad(_) | Item::Zone(_) | Item::End(..) | Item::Beam(_) | Item::Plate(_) => {
            corners(half_size(map, item))
        }
        _ => shape(map, item).map(shape_points).unwrap_or_default(),
    };
    local.into_iter().map(|p| pos + p.rotated(rot)).collect()
}

/// Top left and bottom right of some points.
pub fn bounds(points: &[Vec2]) -> (Vec2, Vec2) {
    let mut out = (vec2(f32::MAX, f32::MAX), vec2(f32::MIN, f32::MIN));
    for p in points {
        out.0 = vec2(out.0.x.min(p.x), out.0.y.min(p.y));
        out.1 = vec2(out.1.x.max(p.x), out.1.y.max(p.y));
    }
    if points.is_empty() { (Vec2::ZERO, Vec2::ZERO) } else { out }
}

/// Box around several items; `None` for none.
pub fn bounds_of<'a>(
    map: &MapDef,
    items: impl IntoIterator<Item = &'a Item>,
) -> Option<(Vec2, Vec2)> {
    let points: Vec<Vec2> = items.into_iter().flat_map(|&i| outline(map, i)).collect();
    (!points.is_empty()).then(|| bounds(&points))
}

/// Whether a point is in a convex or concave outline.
pub fn contains(outline: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    for (i, &a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

pub fn distance_to_line(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    let along = b - a;
    let t = if along.length() < 1e-4 { 0.0 } else { (p - a).dot(along) / along.dot(along) };
    p.distance(a.lerp(b, t.clamp(0.0, 1.0)))
}

fn area(points: &[Vec2]) -> f32 {
    let next = |i: usize| points[(i + 1) % points.len()];
    points.iter().enumerate().map(|(i, a)| a.x * next(i).y - a.y * next(i).x).sum::<f32>() / 2.0
}

/// What is at a point, best guess first: small and handy things before large ones, and what lies
/// in front before what lies behind. `reach` is how far off one may be, in metres.
pub fn hit(map: &MapDef, p: Vec2, reach: f32) -> Vec<Item> {
    let mut found: Vec<(u32, f32, Item)> = vec![];
    for item in all(map) {
        let points = outline(map, item);
        let near = || {
            let n = points.len();
            (0..n).map(|i| distance_to_line(points[i], points[(i + 1) % n], p)).fold(9e9, f32::min)
        };
        let size = area(&points).abs();
        let (rank, size) = match item {
            Item::Joint(i) => {
                // Where something hangs from; pins are under what they hold.
                let j = &map.joints[i];
                let end =
                    |b: BodyRef, at: Vec2| if b == BodyRef::World { p.distance(at) } else { 9e9 };
                let ends = end(j.a, points[0]).min(end(j.b, points[1]));
                if ends < reach * 1.5 && matches!(j.kind, JointKind::Rope { .. }) {
                    (0, ends)
                } else if near() < reach {
                    (3, near())
                } else {
                    continue;
                }
            }
            Item::Zone(_) => {
                if contains(&points, p) {
                    (5, size)
                } else {
                    continue;
                }
            }
            _ if !contains(&points, p) && near() > reach * 0.6 => continue,
            Item::Spawn(_) | Item::End(..) => (1, size),
            Item::Plate(_) => (1, size),
            Item::Prop(_) | Item::Pad(_) | Item::Cannon(_) | Item::Magnet(_) => (2, size),
            Item::Beam(_) => (3, size),
            Item::Hazard(_) | Item::Static(_) => (4, size),
        };
        found.push((rank, size, item));
    }
    found.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal));
    found.into_iter().map(|f| f.2).collect()
}

/// Everything that lies completely in a rectangle.
pub fn inside(map: &MapDef, a: Vec2, b: Vec2) -> Selection {
    let (lo, hi) = bounds(&[a, b]);
    let fits = |item: &Item| {
        let (l, h) = bounds(&outline(map, *item));
        l.x >= lo.x && l.y >= lo.y && h.x <= hi.x && h.y <= hi.y
    };
    let mut out: Selection = all(map).into_iter().filter(fits).collect();
    // Joints are not worth much without what they hold.
    let caught = out.clone();
    out.retain(|item| match item {
        Item::Joint(j) => holds(&map.joints[*j]).all(|p| caught.contains(&Item::Prop(p))),
        _ => true,
    });
    out
}

/// Props that are tied to this one, directly or through others, and itself.
pub fn linked(map: &MapDef, prop: usize) -> BTreeSet<usize> {
    let mut out = BTreeSet::from([prop]);
    loop {
        let before = out.len();
        for j in &map.joints {
            if let (BodyRef::Prop(a), BodyRef::Prop(b)) = (j.a, j.b) {
                let (a, b) = (a as usize, b as usize);
                if out.contains(&a) || out.contains(&b) {
                    out.extend([a, b]);
                }
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

/// What a click on an item selects: contraptions are taken as a whole.
pub fn whole(map: &MapDef, item: Item) -> Selection {
    match item {
        Item::Prop(i) => linked(map, i).into_iter().map(Item::Prop).collect(),
        other => [other].into(),
    }
}

/// Top of the highest platform below a point: something may be up to `slack` inside it, and as
/// far as `reach` above it.
pub fn floor_under(
    map: &MapDef,
    at: Vec2,
    slack: f32,
    reach: f32,
    skip: &Selection,
) -> Option<f32> {
    let mut best: Option<f32> = None;
    for (i, _) in map.statics.iter().enumerate().filter(|(i, _)| !skip.contains(&Item::Static(*i)))
    {
        let points = outline(map, Item::Static(i));
        for (k, &a) in points.iter().enumerate() {
            let b = points[(k + 1) % points.len()];
            if (a.x > at.x) == (b.x > at.x) {
                continue;
            }
            let y = a.y + (b.y - a.y) * (at.x - a.x) / (b.x - a.x);
            // Not the underside.
            let under = contains(&points, vec2(at.x, y + 0.01));
            if under && y >= at.y - slack && y <= at.y + reach && best.is_none_or(|b| y < b) {
                best = Some(y);
            }
        }
    }
    best
}

// ---------------------------------------------------------------- moving and turning

/// The props at the ends of a joint.
pub fn holds(j: &JointDef) -> impl Iterator<Item = usize> + use<> {
    [j.a, j.b].into_iter().filter_map(|b| match b {
        BodyRef::Prop(i) => Some(i as usize),
        BodyRef::World => None,
    })
}

/// Joints that are moved along by themselves: they are selected, and so is what they hold.
fn ride_along(map: &MapDef, items: &Selection) -> Selection {
    let rides = |i: &usize| {
        items.contains(&Item::Joint(*i))
            && holds(&map.joints[*i]).all(|p| items.contains(&Item::Prop(p)))
    };
    (0..map.joints.len()).filter(rides).map(Item::Joint).collect()
}

/// Applies a movement to positions. `turn` is the angle everything is turned by.
fn transform(map: &mut MapDef, items: &Selection, to: impl Fn(Vec2) -> Vec2, turn: f32) {
    // A platform turned on the spot goes on travelling where it did; a group is turned with all
    // that belongs to it.
    let several = items.len() > 1;
    let travel = |m: &mut Option<MotionDef>| {
        if let Some(m) = m
            && several
        {
            m.offset = m.offset.rotated(turn);
        }
    };
    let riding = ride_along(map, items);
    for &item in items {
        match item {
            Item::Static(i) => {
                if let Some((p, d)) = door_of(map, i)
                    && several
                {
                    let offset = &mut map.plates[p].doors[d].offset;
                    *offset = offset.rotated(turn);
                }
                let s = &mut map.statics[i];
                (s.pos, s.rot) = (to(s.pos), wrap(s.rot + turn));
                travel(&mut s.motion);
            }
            Item::Prop(i) => {
                let p = &mut map.props[i];
                (p.pos, p.rot) = (to(p.pos), wrap(p.rot + turn));
            }
            Item::Pad(i) => {
                let p = &mut map.bounce_pads[i];
                (p.pos, p.rot) = (to(p.pos), wrap(p.rot + turn));
                p.launch = p.launch.rotated(turn);
            }
            Item::Hazard(i) => {
                let h = &mut map.hazards[i];
                (h.pos, h.rot) = (to(h.pos), wrap(h.rot + turn));
                travel(&mut h.motion);
            }
            Item::Spawn(i) => map.spawns[i] = to(map.spawns[i]),
            Item::Zone(i) => map.zones[i].pos = to(map.zones[i].pos),
            Item::End(i, end) => {
                let e = &mut map.portals[i].ends[end];
                (e.pos, e.facing) = (to(e.pos), wrap(e.facing + turn));
            }
            Item::Cannon(i) => {
                let c = &mut map.cannons[i];
                (c.pos, c.facing) = (to(c.pos), wrap(c.facing + turn));
            }
            Item::Beam(i) => {
                let b = &mut map.beams[i];
                (b.from, b.to) = (to(b.from), to(b.to));
            }
            Item::Magnet(i) => map.magnets[i].pos = to(map.magnets[i].pos),
            Item::Plate(i) => {
                let p = &mut map.plates[i];
                (p.pos, p.rot) = (to(p.pos), wrap(p.rot + turn));
            }
            Item::Joint(i) => {
                // Where it is fixed to the world; what is fixed to props moves with those.
                if riding.contains(&item) || !holds(&map.joints[i]).any(|_| several) {
                    let j = &mut map.joints[i];
                    for (body, anchor) in [(j.a, &mut j.anchor_a), (j.b, &mut j.anchor_b)] {
                        if body == BodyRef::World {
                            *anchor = to(*anchor);
                        }
                    }
                }
            }
        }
    }
}

/// Between -PI and PI.
pub fn wrap(angle: f32) -> f32 {
    let a = (angle + PI).rem_euclid(TAU) - PI;
    if a.is_finite() { a } else { 0.0 }
}

pub fn translate(map: &mut MapDef, items: &Selection, by: Vec2) {
    transform(map, items, |p| p + by, 0.0);
}
pub fn rotate(map: &mut MapDef, items: &Selection, around: Vec2, by: f32) {
    transform(map, items, |p| around + (p - around).rotated(by), by);
}

/// After props have been moved, turned or resized: brings the joints up to date that were not
/// moved with them (those in `done`). Pins stay where they are on their prop; ropes stay where
/// they are attached above, but keep hanging as they did, and get as long as they have to be.
pub fn settle(before: &MapDef, map: &mut MapDef, done: &Selection) {
    for i in 0..map.joints.len().min(before.joints.len()) {
        // Nor those that were changed themselves.
        if done.contains(&Item::Joint(i)) || map.joints[i] != before.joints[i] {
            continue;
        }
        // Resized props take the places where things are attached with them.
        for first in [true, false] {
            let j = &mut map.joints[i];
            let (body, anchor) =
                if first { (j.a, &mut j.anchor_a) } else { (j.b, &mut j.anchor_b) };
            let BodyRef::Prop(p) = body else { continue };
            let (old, new) = (before.props.get(p as usize), map.props.get(p as usize));
            if let (Some(old), Some(new)) = (old, new)
                && old.shape != new.shape
            {
                let size = |s: &Shape| {
                    let (lo, hi) = bounds(&shape_points(s));
                    hi - lo
                };
                let (o, n) = (size(&old.shape), size(&new.shape));
                let grow = |v: f32, o: f32, n: f32| if o > 0.01 { v * n / o } else { v };
                *anchor = vec2(grow(anchor.x, o.x, n.x), grow(anchor.y, o.y, n.y));
            }
        }
        let ((a0, b0), (a1, b1)) = (anchors(before, i), anchors(map, i));
        let (moved_a, moved_b) = (a0.distance(a1) > 1e-4, b0.distance(b1) > 1e-4);
        if !moved_a && !moved_b {
            continue;
        }
        let j = map.joints[i];
        match j.kind {
            JointKind::Rope { length } => {
                let (mut a, mut b) = (a1, b1);
                if j.a == BodyRef::World {
                    a.x += b1.x - b0.x;
                    map.joints[i].anchor_a = a;
                } else if j.b == BodyRef::World {
                    b.x += a1.x - a0.x;
                    map.joints[i].anchor_b = b;
                }
                let slack = length - a0.distance(b0);
                let length = (a.distance(b) + slack).clamp(0.1, 60.0);
                map.joints[i].kind = JointKind::Rope { length };
            }
            JointKind::Hinge { .. } | JointKind::Weld => {
                let apart = a1 - b1 - (a0 - b0);
                if apart.length() < 1e-4 {
                    continue;
                }
                if j.a == BodyRef::World || (j.b != BodyRef::World && moved_b && !moved_a) {
                    map.joints[i].anchor_a = to_local(map, j.a, b1);
                } else {
                    map.joints[i].anchor_b = to_local(map, j.b, a1);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- taking apart and putting together

/// Removes items, and joints that lose what they hold. Buttons lose platforms that are gone.
pub fn remove(map: &mut MapDef, items: &Selection) {
    // Where in their list those that stay end up.
    let places = |n: usize, item: fn(usize) -> Item| -> BTreeMap<u16, u16> {
        let left = (0..n).filter(|&i| !items.contains(&item(i)));
        left.enumerate().map(|(new, old)| (old as u16, new as u16)).collect()
    };
    let place = places(map.props.len(), Item::Prop);
    let floors = places(map.statics.len(), Item::Static);
    fn sift<T>(list: &mut Vec<T>, keep: impl Fn(usize) -> bool) {
        let mut i = 0;
        list.retain(|_| {
            i += 1;
            keep(i - 1)
        });
    }
    sift(&mut map.joints, |i| !items.contains(&Item::Joint(i)));
    map.joints.retain_mut(|j| {
        [&mut j.a, &mut j.b].into_iter().all(|body| match body {
            BodyRef::World => true,
            BodyRef::Prop(p) => place.get(p).map(|&new| *p = new).is_some(),
        })
    });
    sift(&mut map.statics, |i| !items.contains(&Item::Static(i)));
    sift(&mut map.props, |i| !items.contains(&Item::Prop(i)));
    sift(&mut map.bounce_pads, |i| !items.contains(&Item::Pad(i)));
    sift(&mut map.hazards, |i| !items.contains(&Item::Hazard(i)));
    sift(&mut map.spawns, |i| !items.contains(&Item::Spawn(i)));
    sift(&mut map.zones, |i| !items.contains(&Item::Zone(i)));
    sift(&mut map.portals, |i| (0..2).all(|end| !items.contains(&Item::End(i, end))));
    sift(&mut map.cannons, |i| !items.contains(&Item::Cannon(i)));
    sift(&mut map.beams, |i| !items.contains(&Item::Beam(i)));
    sift(&mut map.magnets, |i| !items.contains(&Item::Magnet(i)));
    sift(&mut map.plates, |i| !items.contains(&Item::Plate(i)));
    for p in &mut map.plates {
        p.doors.retain_mut(|d| floors.get(&d.piece).map(|&new| d.piece = new).is_some());
    }
}

/// A map of only these items, with the joints between them (and to the world). Half a portal
/// brings the other half along; buttons keep those of their platforms that are in it.
pub fn extract(map: &MapDef, items: &Selection) -> MapDef {
    let has = |item: Item| items.contains(&item);
    let mut out = MapDef { theme: map.theme, half_size: map.half_size, ..Default::default() };
    let mut place = BTreeMap::new();
    for (i, p) in map.props.iter().enumerate().filter(|(i, _)| has(Item::Prop(*i))) {
        place.insert(i as u16, out.props.len() as u16);
        out.props.push(p.clone());
    }
    let pick = |body: BodyRef| match body {
        BodyRef::World => Some(BodyRef::World),
        BodyRef::Prop(p) => place.get(&p).map(|&new| BodyRef::Prop(new)),
    };
    out.joints = map
        .joints
        .iter()
        .filter_map(|j| Some(JointDef { a: pick(j.a)?, b: pick(j.b)?, ..*j }))
        .filter(|j| holds(j).next().is_some())
        .collect();
    fn picked<T: Clone>(list: &[T], keep: impl Fn(usize) -> bool) -> Vec<T> {
        list.iter().enumerate().filter(|(i, _)| keep(*i)).map(|(_, x)| x.clone()).collect()
    }
    out.statics = picked(&map.statics, |i| has(Item::Static(i)));
    out.bounce_pads = picked(&map.bounce_pads, |i| has(Item::Pad(i)));
    out.hazards = picked(&map.hazards, |i| has(Item::Hazard(i)));
    out.spawns = picked(&map.spawns, |i| has(Item::Spawn(i)));
    out.zones = picked(&map.zones, |i| has(Item::Zone(i)));
    out.portals = picked(&map.portals, |i| has(Item::End(i, 0)) || has(Item::End(i, 1)));
    out.cannons = picked(&map.cannons, |i| has(Item::Cannon(i)));
    out.beams = picked(&map.beams, |i| has(Item::Beam(i)));
    out.magnets = picked(&map.magnets, |i| has(Item::Magnet(i)));
    out.plates = picked(&map.plates, |i| has(Item::Plate(i)));
    let chosen = (0..map.statics.len()).filter(|&i| has(Item::Static(i)));
    let floors: BTreeMap<u16, u16> =
        chosen.enumerate().map(|(new, old)| (old as u16, new as u16)).collect();
    for p in &mut out.plates {
        p.doors.retain_mut(|d| floors.get(&d.piece).map(|&new| d.piece = new).is_some());
    }
    out
}

pub fn is_empty(map: &MapDef) -> bool {
    all(map).is_empty()
}

/// Adds everything in `part` to the map. Returns the new items, without joints, as moving their
/// props takes those along.
pub fn insert(map: &mut MapDef, part: &MapDef) -> Selection {
    let mut out = Selection::new();
    let first = map.props.len() as u16;
    let first_floor = map.statics.len() as u16;
    out.extend((0..part.statics.len()).map(|i| Item::Static(map.statics.len() + i)));
    out.extend((0..part.props.len()).map(|i| Item::Prop(map.props.len() + i)));
    out.extend((0..part.bounce_pads.len()).map(|i| Item::Pad(map.bounce_pads.len() + i)));
    out.extend((0..part.hazards.len()).map(|i| Item::Hazard(map.hazards.len() + i)));
    out.extend((0..part.spawns.len()).map(|i| Item::Spawn(map.spawns.len() + i)));
    out.extend((0..part.zones.len()).map(|i| Item::Zone(map.zones.len() + i)));
    for i in 0..part.portals.len() {
        out.extend([0, 1].map(|end| Item::End(map.portals.len() + i, end)));
    }
    out.extend((0..part.cannons.len()).map(|i| Item::Cannon(map.cannons.len() + i)));
    out.extend((0..part.beams.len()).map(|i| Item::Beam(map.beams.len() + i)));
    out.extend((0..part.magnets.len()).map(|i| Item::Magnet(map.magnets.len() + i)));
    out.extend((0..part.plates.len()).map(|i| Item::Plate(map.plates.len() + i)));
    let shift = |body: BodyRef| match body {
        BodyRef::World => body,
        BodyRef::Prop(p) => BodyRef::Prop(p + first),
    };
    map.statics.extend_from_slice(&part.statics);
    map.props.extend_from_slice(&part.props);
    map.joints.extend(part.joints.iter().map(|j| JointDef { a: shift(j.a), b: shift(j.b), ..*j }));
    map.bounce_pads.extend_from_slice(&part.bounce_pads);
    map.hazards.extend_from_slice(&part.hazards);
    map.spawns.extend_from_slice(&part.spawns);
    map.zones.extend_from_slice(&part.zones);
    map.portals.extend_from_slice(&part.portals);
    map.cannons.extend_from_slice(&part.cannons);
    map.beams.extend_from_slice(&part.beams);
    map.magnets.extend_from_slice(&part.magnets);
    map.plates.extend(part.plates.iter().map(|p| {
        let door = |d: &DoorDef| DoorDef { piece: d.piece + first_floor, ..*d };
        PlateDef { doors: p.doors.iter().map(door).collect(), ..p.clone() }
    }));
    out
}

/// Moves a whole part, as returned by [`extract`].
pub fn shift(part: &mut MapDef, by: Vec2) {
    let items: Selection = all(part).into_iter().collect();
    translate(part, &items, by);
}

// ---------------------------------------------------------------- mirror images

fn flip(p: Vec2) -> Vec2 {
    vec2(-p.x, p.y)
}
fn flip_shape(shape: &mut Shape) {
    if let Shape::Poly { points } = shape {
        points.reverse();
        points.iter_mut().for_each(|p| *p = flip(*p));
    }
}
fn flip_motion(motion: &mut Option<MotionDef>) {
    if let Some(m) = motion {
        (m.offset, m.spin) = (flip(m.offset), -m.spin);
    }
}
fn flip_joint(j: &mut JointDef) {
    (j.anchor_a, j.anchor_b) = (flip(j.anchor_a), flip(j.anchor_b));
    turn_joint(j);
}
/// Whatever a hinge does, it does the other way.
fn turn_joint(j: &mut JointDef) {
    if let JointKind::Hinge { limits, motor } = &mut j.kind {
        *limits = limits.map(|(lo, hi)| (-hi, -lo));
        if let Some(m) = motor {
            m.speed = -m.speed;
        }
    }
}

/// The mirror image of a whole map or part, left and right swapped.
pub fn mirrored(map: &MapDef) -> MapDef {
    let mut m = map.clone();
    for s in &mut m.statics {
        (s.pos, s.rot, s.belt) = (flip(s.pos), -s.rot, -s.belt);
        flip_shape(&mut s.shape);
        flip_motion(&mut s.motion);
    }
    for p in &mut m.props {
        (p.pos, p.rot) = (flip(p.pos), -p.rot);
        flip_shape(&mut p.shape);
    }
    m.joints.iter_mut().for_each(flip_joint);
    for p in &mut m.bounce_pads {
        (p.pos, p.rot, p.launch) = (flip(p.pos), -p.rot, flip(p.launch));
    }
    for h in &mut m.hazards {
        (h.pos, h.rot) = (flip(h.pos), -h.rot);
        flip_shape(&mut h.shape);
        flip_motion(&mut h.motion);
    }
    m.spawns.iter_mut().for_each(|s| *s = flip(*s));
    for z in &mut m.zones {
        z.pos = flip(z.pos);
        if let ZoneKind::Wind { push, .. } = &mut z.kind {
            *push = flip(*push);
        }
    }
    for e in m.portals.iter_mut().flat_map(|p| &mut p.ends) {
        (e.pos, e.facing) = (flip(e.pos), wrap(PI - e.facing));
    }
    for c in &mut m.cannons {
        (c.pos, c.facing) = (flip(c.pos), wrap(PI - c.facing));
    }
    for b in &mut m.beams {
        (b.from, b.to, b.spin) = (flip(b.from), flip(b.to), -b.spin);
    }
    m.magnets.iter_mut().for_each(|x| x.pos = flip(x.pos));
    for p in &mut m.plates {
        (p.pos, p.rot) = (flip(p.pos), -p.rot);
        p.doors.iter_mut().for_each(|d| d.offset = flip(d.offset));
    }
    m
}

/// Items with all joints of the props among them. `None` if one of those holds something else, too,
/// or if there is nothing but joints.
pub fn with_joints(map: &MapDef, items: &Selection) -> Option<Selection> {
    let mut out = items.clone();
    out.retain(|i| !matches!(i, Item::Joint(_)));
    if out.is_empty() {
        return None;
    }
    for (i, j) in map.joints.iter().enumerate() {
        let held: Vec<bool> = holds(j).map(|p| items.contains(&Item::Prop(p))).collect();
        if held.contains(&true) {
            if held.contains(&false) {
                return None;
            }
            out.insert(Item::Joint(i));
        }
    }
    Some(out)
}

/// Swaps left and right of some items, which include the joints of props. Something at `x` ends up
/// at `axis - x`. All of them stay in their places in the lists, so that whatever refers to them
/// still does: wires stay connected, and the other end of a portal where it is.
pub fn flip_over(map: &mut MapDef, items: &Selection, axis: f32) {
    let mut image = mirrored(map);
    shift(&mut image, vec2(axis, 0.0));
    for &item in items {
        match item {
            Item::Static(i) => {
                map.statics[i] = image.statics[i].clone();
                // Doors leave the other way.
                if let Some((p, d)) = door_of(map, i) {
                    let door = &mut map.plates[p].doors[d];
                    door.offset = flip(door.offset);
                }
            }
            Item::Prop(i) => map.props[i] = image.props[i].clone(),
            Item::Joint(i) => map.joints[i] = image.joints[i],
            Item::Pad(i) => map.bounce_pads[i] = image.bounce_pads[i],
            Item::Hazard(i) => map.hazards[i] = image.hazards[i].clone(),
            Item::Spawn(i) => map.spawns[i] = image.spawns[i],
            Item::Zone(i) => map.zones[i] = image.zones[i],
            Item::End(i, end) => map.portals[i].ends[end] = image.portals[i].ends[end],
            Item::Cannon(i) => map.cannons[i] = image.cannons[i],
            Item::Beam(i) => map.beams[i] = image.beams[i],
            Item::Magnet(i) => map.magnets[i] = image.magnets[i],
            Item::Plate(i) => {
                let doors = std::mem::take(&mut map.plates[i].doors);
                map.plates[i] = PlateDef { doors, ..image.plates[i].clone() };
            }
        }
    }
}

/// How different two angles are, for things that look the same after a turn of `every`.
fn angle_gap(a: f32, b: f32, every: f32) -> f32 {
    let d = (a - b).rem_euclid(every);
    d.min(every - d)
}

fn like(a: &Shape, b: &Shape) -> bool {
    match (a, b) {
        (Shape::Ball { radius: a }, Shape::Ball { radius: b }) => (a - b).abs() < SAME,
        (Shape::Box { half: a }, Shape::Box { half: b }) => a.distance(*b) < SAME,
        (Shape::Poly { points: a }, Shape::Poly { points: b }) => {
            let n = a.len();
            n == b.len() && (0..n).any(|k| (0..n).all(|i| a[i].distance(b[(i + k) % n]) < SAME))
        }
        _ => false,
    }
}
fn round(shape: &Shape) -> f32 {
    match shape {
        Shape::Ball { .. } => 1e-3,
        Shape::Box { .. } => PI,
        Shape::Poly { .. } => TAU,
    }
}

/// The item that is the mirror image of this one, maybe itself.
pub fn twin(map: &MapDef, flipped: &MapDef, item: Item) -> Option<Item> {
    let (pos, rot) = pose(flipped, item);
    let mut best: Option<(f32, Item)> = None;
    let mut offer = |other: Item, off: f32| {
        // Itself last, if there is anything else in the same place.
        let off = off + if other == item { 0.01 } else { 0.0 };
        if best.is_none_or(|b| off < b.0) {
            best = Some((off, other));
        }
    };
    let near = |other: Item| pose(map, other).0.distance(pos) < SAME;
    match item {
        Item::Static(i) => {
            let s = &flipped.statics[i];
            for (k, o) in map.statics.iter().enumerate().filter(|(k, _)| near(Item::Static(*k))) {
                let gap = angle_gap(o.rot, rot, round(&s.shape));
                if like(&s.shape, &o.shape) && gap < SAME {
                    offer(Item::Static(k), gap);
                }
            }
        }
        Item::Prop(i) => {
            let p = &flipped.props[i];
            for (k, o) in map.props.iter().enumerate().filter(|(k, _)| near(Item::Prop(*k))) {
                let gap = angle_gap(o.rot, rot, round(&p.shape));
                // It hardly matters how a windmill stands.
                let same = p.kind == o.kind && like(&p.shape, &o.shape);
                if same && (gap < SAME || p.kind == PropKind::Spinner) {
                    offer(Item::Prop(k), gap);
                }
            }
        }
        Item::Joint(i) => {
            let (a, b) = anchors(flipped, i);
            for (k, o) in map.joints.iter().enumerate() {
                let (c, d) = anchors(map, k);
                let kind = |j: &JointDef| std::mem::discriminant(&j.kind);
                let bodies = |j: &JointDef| (j.a == BodyRef::World, j.b == BodyRef::World);
                let j = &flipped.joints[i];
                let gap = a.distance(c).max(b.distance(d));
                if gap < SAME * 2.0 && kind(j) == kind(o) && bodies(j) == bodies(o) {
                    offer(Item::Joint(k), gap);
                }
            }
        }
        Item::Pad(i) => {
            for (k, o) in map.bounce_pads.iter().enumerate().filter(|(k, _)| near(Item::Pad(*k))) {
                let gap = angle_gap(o.rot, rot, PI);
                if o.half.distance(flipped.bounce_pads[i].half) < SAME && gap < SAME {
                    offer(Item::Pad(k), gap);
                }
            }
        }
        Item::Hazard(i) => {
            let h = &flipped.hazards[i];
            for (k, o) in map.hazards.iter().enumerate().filter(|(k, _)| near(Item::Hazard(*k))) {
                let gap = angle_gap(o.rot, rot, round(&h.shape));
                if h.kind == o.kind && like(&h.shape, &o.shape) && gap < SAME {
                    offer(Item::Hazard(k), gap);
                }
            }
        }
        Item::Spawn(_) => {
            for k in (0..map.spawns.len()).filter(|&k| near(Item::Spawn(k))) {
                offer(Item::Spawn(k), 0.0);
            }
        }
        Item::Zone(i) => {
            let z = &flipped.zones[i];
            let kind = |z: &ZoneDef| std::mem::discriminant(&z.kind);
            for (k, o) in map.zones.iter().enumerate().filter(|(k, _)| near(Item::Zone(*k))) {
                if kind(z) == kind(o) && z.half.distance(o.half) < SAME {
                    offer(Item::Zone(k), 0.0);
                }
            }
        }
        Item::End(i, _) => {
            for (k, o) in map.portals.iter().enumerate() {
                for end in [0, 1].into_iter().filter(|&end| near(Item::End(k, end))) {
                    let gap = angle_gap(o.ends[end].facing, rot, TAU);
                    if (o.half - flipped.portals[i].half).abs() < SAME && gap < SAME {
                        offer(Item::End(k, end), gap);
                    }
                }
            }
        }
        Item::Cannon(_) => {
            for (k, o) in map.cannons.iter().enumerate().filter(|(k, _)| near(Item::Cannon(*k))) {
                let gap = angle_gap(o.facing, rot, TAU);
                if gap < SAME {
                    offer(Item::Cannon(k), gap);
                }
            }
        }
        Item::Beam(i) => {
            let b = &flipped.beams[i];
            // It matters which end it turns around, if it does.
            let every = if b.spin == 0.0 { PI } else { TAU };
            for (k, o) in map.beams.iter().enumerate().filter(|(k, _)| near(Item::Beam(*k))) {
                let gap = angle_gap((o.to - o.from).angle(), rot, every);
                let same = (o.from.distance(o.to) - b.from.distance(b.to)).abs() < SAME;
                if same && gap < SAME {
                    offer(Item::Beam(k), gap);
                }
            }
        }
        Item::Magnet(i) => {
            let m = &flipped.magnets[i];
            for (k, o) in map.magnets.iter().enumerate().filter(|(k, _)| near(Item::Magnet(*k))) {
                if (o.radius - m.radius).abs() < SAME {
                    offer(Item::Magnet(k), 0.0);
                }
            }
        }
        Item::Plate(i) => {
            for (k, o) in map.plates.iter().enumerate().filter(|(k, _)| near(Item::Plate(*k))) {
                let gap = angle_gap(o.rot, rot, PI);
                if o.half.distance(flipped.plates[i].half) < SAME && gap < SAME {
                    offer(Item::Plate(k), gap);
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// Makes `to` the mirror image of `from`.
fn reflect(map: &mut MapDef, from: Item, to: Item) {
    let flipped = mirrored(&extract_one(map, from));
    match (from, to) {
        (Item::Static(_), Item::Static(k)) => map.statics[k] = flipped.statics[0].clone(),
        (Item::Prop(_), Item::Prop(k)) => map.props[k] = flipped.props[0].clone(),
        (Item::Pad(_), Item::Pad(k)) => map.bounce_pads[k] = flipped.bounce_pads[0],
        (Item::Hazard(_), Item::Hazard(k)) => map.hazards[k] = flipped.hazards[0].clone(),
        (Item::Spawn(_), Item::Spawn(k)) => map.spawns[k] = flipped.spawns[0],
        (Item::Zone(_), Item::Zone(k)) => map.zones[k] = flipped.zones[0],
        (Item::End(_, a), Item::End(k, b)) => {
            map.portals[k].ends[b] = flipped.portals[0].ends[a];
            map.portals[k].half = flipped.portals[0].half;
        }
        (Item::Cannon(_), Item::Cannon(k)) => map.cannons[k] = flipped.cannons[0],
        (Item::Beam(_), Item::Beam(k)) => map.beams[k] = flipped.beams[0],
        (Item::Magnet(_), Item::Magnet(k)) => map.magnets[k] = flipped.magnets[0],
        // It keeps its own platforms; see `reflect_doors`.
        (Item::Plate(_), Item::Plate(k)) => {
            let doors = std::mem::take(&mut map.plates[k].doors);
            map.plates[k] = PlateDef { doors, ..flipped.plates[0].clone() };
        }
        // Once everything else is in its place.
        (Item::Joint(i), Item::Joint(k)) => {
            let (mut new, old) = (map.joints[i], map.joints[k]);
            flip_joint(&mut new);
            let (a, b) = anchors(map, i);
            let (mut a, mut b) = (flip(a), flip(b));
            // The images may be tied the other way round.
            let from = |body, to| match (body, to) {
                (BodyRef::Prop(p), BodyRef::Prop(q)) => {
                    let at = |p: u16| map.props[p as usize].pos;
                    flip(at(p)).distance(at(q))
                }
                _ => 0.0,
            };
            if from(new.a, old.a) + from(new.b, old.b) > from(new.a, old.b) + from(new.b, old.a) {
                (a, b) = (b, a);
                turn_joint(&mut new);
            }
            let (anchor_a, anchor_b) = (to_local(map, old.a, a), to_local(map, old.b, b));
            map.joints[k] = JointDef { a: old.a, b: old.b, anchor_a, anchor_b, ..new };
        }
        _ => {}
    }
}

/// Where platforms go to that have changed that: their mirror images do likewise.
fn reflect_doors(base: &MapDef, flipped: &MapDef, map: &mut MapDef) {
    for i in 0..base.statics.len() {
        let (Some((p, d)), Some(Item::Static(t))) =
            (door_of(base, i), twin(base, flipped, Item::Static(i)))
        else {
            continue;
        };
        let Some((q, e)) = door_of(base, t).filter(|_| t != i) else { continue };
        let door = |plate: usize, door: usize| map.plates.get(plate)?.doors.get(door).copied();
        let (Some(new), Some(other)) = (door(p, d), door(q, e)) else { continue };
        let old = (base.plates[p].doors[d], base.plates[q].doors[e]);
        if new.piece == old.0.piece && new.offset != old.0.offset && other == old.1 {
            map.plates[q].doors[e].offset = flip(new.offset);
        }
    }
}

/// One item by itself, joints without what they hold.
fn extract_one(map: &MapDef, item: Item) -> MapDef {
    match item {
        Item::Joint(_) => MapDef::default(),
        _ => extract(map, &[item].into()),
    }
}

/// Puts something that is its own mirror image back into the middle.
fn centre(map: &mut MapDef, item: Item) {
    let upright = |rot: f32, shape: &Shape| match shape {
        Shape::Box { .. } => (rot / FRAC_PI_2).round() * FRAC_PI_2,
        _ => 0.0,
    };
    match item {
        Item::Static(i) => {
            let s = &mut map.statics[i];
            (s.pos.x, s.rot) = (0.0, upright(s.rot, &s.shape));
        }
        // What tilts is likely to be on a hinge.
        Item::Prop(i) => map.props[i].pos.x = 0.0,
        Item::Pad(i) => map.bounce_pads[i].pos.x = 0.0,
        Item::Hazard(i) => map.hazards[i].pos.x = 0.0,
        Item::Spawn(i) => map.spawns[i].x = 0.0,
        Item::Zone(i) => map.zones[i].pos.x = 0.0,
        Item::End(i, end) => map.portals[i].ends[end].pos.x = 0.0,
        Item::Cannon(i) => map.cannons[i].pos.x = 0.0,
        Item::Beam(i) => {
            let b = &mut map.beams[i];
            let x = (b.from.x + b.to.x) / 2.0;
            (b.from.x, b.to.x) = (b.from.x - x, b.to.x - x);
        }
        Item::Magnet(i) => map.magnets[i].pos.x = 0.0,
        Item::Plate(i) => map.plates[i].pos.x = 0.0,
        Item::Joint(_) => {}
    }
}

/// Changes some items by means of `op` and brings along what depends on them: joints and, with
/// `mirror`, the mirror images. If both an item and its image are to be changed, the one on the
/// side of `lead` counts.
pub fn edit(
    base: &MapDef,
    items: &Selection,
    mirror: bool,
    lead: f32,
    op: impl FnOnce(&mut MapDef, &Selection),
) -> MapDef {
    let mut map = base.clone();
    let mut chosen = items.clone();
    let (mut pairs, mut middle) = (vec![], vec![]);
    if mirror {
        let flipped = mirrored(base);
        let side = if lead < 0.0 { -1.0 } else { 1.0 };
        let mut order: Vec<Item> = items.iter().copied().collect();
        order.sort_by_key(|&i| pose(base, i).0.x * side < 0.0);
        let mut taken = Selection::new();
        for item in order {
            if taken.contains(&item) {
                chosen.remove(&item);
                continue;
            }
            match twin(base, &flipped, item) {
                Some(t) if t == item => middle.push(item),
                Some(t) if taken.insert(t) => pairs.push((item, t)),
                _ => {}
            }
        }
    }
    op(&mut map, &chosen);
    middle.into_iter().for_each(|item| centre(&mut map, item));
    pairs.sort_by_key(|p| matches!(p.0, Item::Joint(_)));
    for &(from, to) in &pairs {
        reflect(&mut map, from, to);
    }
    if mirror {
        reflect_doors(base, &mirrored(base), &mut map);
    }
    fit_travel(&mut map);
    // Joints that moved with their props are fine; with new values of their own, too.
    let mut done = ride_along(base, &chosen);
    let images = |s: &Selection| -> Vec<Item> {
        pairs.iter().filter(|p| s.contains(&p.0)).map(|p| p.1).collect()
    };
    let more = images(&done);
    done.extend(more);
    settle(base, &mut map, &done);
    map
}

/// The items themselves and their mirror images.
pub fn with_twins(map: &MapDef, items: &Selection) -> Selection {
    let flipped = mirrored(map);
    let twins = items.iter().filter_map(|&i| twin(map, &flipped, i));
    twins.chain(items.iter().copied()).collect()
}

/// Whether something is its own mirror image, so that adding that would only double it.
pub fn is_symmetric(part: &MapDef) -> bool {
    let flipped = mirrored(part);
    all(part).into_iter().all(|i| twin(part, &flipped, i).is_some())
}

/// Adds a part, and its mirror image if asked to and different.
pub fn add(map: &mut MapDef, part: &MapDef, mirror: bool) -> Selection {
    let out = insert(map, part);
    if mirror && !is_symmetric(part) {
        insert(map, &mirrored(part));
    }
    out
}

/// Replaces the right half by the mirror image of the left one, or the other way round. What
/// crosses the middle stays if it is in the middle, and otherwise counts by where most of it is.
pub fn make_symmetric(map: &MapDef, left: bool) -> MapDef {
    let side = if left { -1.0 } else { 1.0 };
    let (mut keep, mut drop) = (Selection::new(), Selection::new());
    let mut middle = Selection::new();
    let mut seen = Selection::new();
    for item in all(map).into_iter().filter(|i| !matches!(i, Item::Joint(_))) {
        if !seen.insert(item) {
            continue;
        }
        // Contraptions and portals stay together.
        let mut group = whole(map, item);
        if let Item::End(i, _) = item {
            group = [Item::End(i, 0), Item::End(i, 1)].into();
        }
        // So do buttons and what they move.
        let button = match item {
            Item::Plate(i) => Some(i),
            Item::Static(i) => door_of(map, i).map(|d| d.0),
            _ => None,
        };
        if let Some(p) = button {
            group = map.plates[p].doors.iter().map(|d| Item::Static(d.piece as usize)).collect();
            group.insert(Item::Plate(p));
        }
        seen.extend(group.iter().copied());
        let x: f32 =
            group.iter().map(|&i| pose(map, i).0.x).sum::<f32>() / group.len().max(1) as f32;
        let part = extract(map, &group);
        if is_symmetric(&part) || (x.abs() < 0.1 && matches!(item, Item::Prop(_))) {
            middle.extend(group);
        } else if x * side >= 0.0 {
            keep.extend(group);
        } else {
            drop.extend(group);
        }
    }
    let half = extract(map, &keep);
    let mut out = map.clone();
    remove(&mut out, &drop);
    insert(&mut out, &mirrored(&half));
    out
}

// ---------------------------------------------------------------- shapes

/// Whether a polygon is one that platforms can have.
pub fn is_convex(points: &[Vec2]) -> bool {
    let n = points.len();
    let turn = area(points).signum();
    let cross = |i: usize| {
        let (a, b, c) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
        let (e, f) = (b - a, c - b);
        e.x * f.y - e.y * f.x
    };
    n >= 3
        && area(points).abs() > 0.02
        && (0..n).all(|i| {
            cross(i) * turn > -1e-3 && points[i].distance(points[(i + 1) % n]) > 0.03
        })
        // Not around more than once.
        && {
            let (lo, hi) = bounds(points);
            area(points).abs() <= (hi.x - lo.x) * (hi.y - lo.y) * 1.01
        }
}

/// The convex outline around some points, clockwise on the screen.
pub fn hull(points: &[Vec2]) -> Vec<Vec2> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap_or(std::cmp::Ordering::Equal));
    sorted.dedup_by(|a, b| a.distance(*b) < 0.05);
    let cross = |o: Vec2, a: Vec2, b: Vec2| {
        let (a, b) = (a - o, b - o);
        a.x * b.y - a.y * b.x
    };
    let chain = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut out: Vec<Vec2> = vec![];
        for p in points {
            while out.len() > 1 && cross(out[out.len() - 2], out[out.len() - 1], p) <= 1e-4 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut out = chain(&mut sorted.iter().copied());
    out.extend(chain(&mut sorted.iter().rev().copied()));
    out
}

/// A polygon with its position in its middle, from points in the world.
pub fn poly(points: &[Vec2]) -> (Shape, Vec2) {
    let (lo, hi) = bounds(points);
    let mid = lo.lerp(hi, 0.5);
    (Shape::Poly { points: points.iter().map(|&p| p - mid).collect() }, mid)
}

// ---------------------------------------------------------------- unknown maps

/// Drafts may have this many times as much of everything as finished maps.
const DRAFT: usize = 2;

/// What there is of everything: its name, how much of it, and how much a draft may have.
fn stock(map: &MapDef) -> [(&'static str, usize, usize); 12] {
    [
        ("platforms", map.statics.len(), limits::STATICS),
        ("things", map.props.len(), limits::PROPS),
        ("joints", map.joints.len(), limits::JOINTS),
        ("bounce pads", map.bounce_pads.len(), limits::BOUNCE_PADS),
        ("hazards", map.hazards.len(), limits::HAZARDS),
        ("spawn points", map.spawns.len(), limits::MAX_SPAWNS),
        ("zones", map.zones.len(), limits::ZONES),
        ("portals", map.portals.len(), limits::PORTALS),
        ("cannons", map.cannons.len(), limits::CANNONS),
        ("lasers", map.beams.len(), limits::BEAMS),
        ("magnets", map.magnets.len(), limits::MAGNETS),
        ("buttons", map.plates.len(), limits::PLATES),
    ]
    .map(|(name, n, most)| (name, n, most * DRAFT))
}

/// How many elements are too many even for a draft, and so do not survive [`sanitize`].
pub fn surplus(map: &MapDef) -> usize {
    stock(map).iter().map(|(_, n, most)| n.saturating_sub(*most)).sum()
}

/// Why a map must not grow into another one: it could not be read again from its file.
pub fn no_room(before: &MapDef, after: &MapDef) -> Option<String> {
    let grown = stock(before).into_iter().zip(stock(after));
    let (name, _, most) = grown.filter(|(b, a)| a.1 > a.2 && a.1 > b.1).map(|x| x.1).next()?;
    Some(format!("That is too much: not even a draft can have more than {most} {name}"))
}

/// Whether the rules have nothing against a shape.
fn allowed(shape: &Shape) -> bool {
    let probe = MapDef {
        half_size: vec2(*limits::HALF_WIDTH.end(), *limits::HALF_HEIGHT.end()),
        statics: vec![StaticDef::new(shape.clone(), Vec2::ZERO)],
        ..Default::default()
    };
    !tumblefire_core::maps::problems(&probe).iter().any(|e| e.part == MapPart::Static(0))
}

/// Makes a map from who knows where fit for being shown and edited, however wrong it is: numbers
/// are numbers and not huge, shapes have an area, joints refer to props that exist, and there are
/// not masses of anything. It may still break the rules; one that does not is left as it is.
pub fn sanitize(map: &mut MapDef) {
    fn num(v: &mut f32, lo: f32, hi: f32) {
        *v = if v.is_finite() { v.clamp(lo, hi) } else { 0f32.clamp(lo, hi) };
    }
    fn point(p: &mut Vec2, far: f32) {
        num(&mut p.x, -far, far);
        num(&mut p.y, -far, far);
    }
    /// The rules allow smaller ones than [`is_convex`].
    fn is_sound(s: &Shape) -> bool {
        let Shape::Poly { points } = s else { return true };
        allowed(s) || is_convex(points) && tumblefire_core::sim::collider(s).is_some()
    }
    fn fix_shape(s: &mut Shape) {
        match s {
            Shape::Ball { radius } => num(radius, 0.05, 40.0),
            Shape::Box { half } => {
                num(&mut half.x, 0.05, 40.0);
                num(&mut half.y, 0.05, 40.0);
            }
            Shape::Poly { points } => {
                points.truncate(limits::POLY_POINTS);
                points.iter_mut().for_each(|p| point(p, 40.0));
                let given = points.clone();
                if is_sound(s) {
                    return;
                }
                *s = Shape::Poly { points: hull(&given) };
                if !is_sound(s) {
                    // At least as large as it was.
                    let (lo, hi) = bounds(&given);
                    let half = (hi - lo) * 0.5;
                    *s = Shape::Box { half: vec2(half.x.max(0.05), half.y.max(0.05)) };
                }
            }
        }
    }
    fn fix_motion(m: &mut Option<MotionDef>) {
        if let Some(m) = m {
            point(&mut m.offset, 64.0);
            num(&mut m.period, 0.0, 120.0);
            num(&mut m.phase, 0.0, 1.0);
            num(&mut m.spin, -12.0, 12.0);
        }
    }
    const FAR: f32 = 80.0;
    let visible = |c: &char| !c.is_control() && !invisible(*c);
    map.name = map.name.chars().filter(visible).take(limits::NAME_CHARS).collect();
    num(&mut map.half_size.x, *limits::HALF_WIDTH.start(), *limits::HALF_WIDTH.end());
    num(&mut map.half_size.y, *limits::HALF_HEIGHT.start(), *limits::HALF_HEIGHT.end());
    num(&mut map.kill_margin, *limits::KILL_MARGIN.start(), *limits::KILL_MARGIN.end());
    map.statics.truncate(limits::STATICS * DRAFT);
    map.props.truncate(limits::PROPS * DRAFT);
    map.joints.truncate(limits::JOINTS * DRAFT);
    map.bounce_pads.truncate(limits::BOUNCE_PADS * DRAFT);
    map.hazards.truncate(limits::HAZARDS * DRAFT);
    map.spawns.truncate(limits::MAX_SPAWNS * DRAFT);
    map.zones.truncate(limits::ZONES * DRAFT);
    map.portals.truncate(limits::PORTALS * DRAFT);
    map.cannons.truncate(limits::CANNONS * DRAFT);
    map.beams.truncate(limits::BEAMS * DRAFT);
    map.magnets.truncate(limits::MAGNETS * DRAFT);
    map.plates.truncate(limits::PLATES * DRAFT);
    for s in &mut map.statics {
        point(&mut s.pos, FAR);
        num(&mut s.rot, -100.0, 100.0);
        num(&mut s.belt, -limits::BELT, limits::BELT);
        if let Some(c) = &mut s.crumble {
            num(&mut c.delay, *limits::CRUMBLE_DELAY.start(), *limits::CRUMBLE_DELAY.end());
            num(&mut c.gone, *limits::CRUMBLE_GONE.start(), *limits::CRUMBLE_GONE.end());
        }
        if let Some(b) = &mut s.brick {
            num(&mut b.hp, *limits::BRICK_HP.start(), *limits::BRICK_HP.end());
            num(&mut b.back, 0.0, *limits::BRICK_BACK.end());
        }
        fix_shape(&mut s.shape);
        fix_motion(&mut s.motion);
    }
    for p in &mut map.props {
        point(&mut p.pos, FAR);
        num(&mut p.rot, -100.0, 100.0);
        num(&mut p.density, 0.1, 10.0);
        if let Some(hp) = &mut p.hp {
            num(hp, 1.0, 5000.0);
        }
        fix_shape(&mut p.shape);
    }
    let props = map.props.len();
    map.joints.retain(|j| holds(j).all(|p| p < props) && holds(j).next().is_some());
    for j in &mut map.joints {
        point(&mut j.anchor_a, FAR);
        point(&mut j.anchor_b, FAR);
        match &mut j.kind {
            JointKind::Hinge { limits, motor } => {
                if let Some((lo, hi)) = limits {
                    num(lo, -10.0, 10.0);
                    num(hi, -10.0, 10.0);
                    (*lo, *hi) = (lo.min(*hi), hi.max(*lo));
                }
                if let Some(m) = motor {
                    num(&mut m.speed, -12.0, 12.0);
                    num(&mut m.max_torque, 0.0, 5000.0);
                }
            }
            JointKind::Rope { length } => num(length, 0.1, 60.0),
            JointKind::Weld => {}
        }
    }
    for p in &mut map.bounce_pads {
        point(&mut p.pos, FAR);
        num(&mut p.half.x, 0.05, 6.0);
        num(&mut p.half.y, 0.05, 6.0);
        num(&mut p.rot, -100.0, 100.0);
        point(&mut p.launch, 40.0);
    }
    for h in &mut map.hazards {
        point(&mut h.pos, FAR);
        num(&mut h.rot, -100.0, 100.0);
        num(&mut h.damage_per_second, 0.0, 1000.0);
        num(&mut h.knockback, 0.0, 30.0);
        fix_shape(&mut h.shape);
        fix_motion(&mut h.motion);
    }
    map.spawns.iter_mut().for_each(|s| point(s, FAR));
    for z in &mut map.zones {
        point(&mut z.pos, FAR);
        num(&mut z.half.x, 0.05, 40.0);
        num(&mut z.half.y, 0.05, 40.0);
        match &mut z.kind {
            ZoneKind::Wind { push, gust } => {
                point(push, limits::WIND);
                num(gust, 0.0, *limits::GUST.end());
            }
            ZoneKind::Gravity { scale } => {
                num(scale, *limits::GRAVITY.start(), *limits::GRAVITY.end())
            }
            ZoneKind::Water => {}
        }
    }
    for p in &mut map.portals {
        num(&mut p.half, *limits::PORTAL_HALF.start(), *limits::PORTAL_HALF.end());
        for e in &mut p.ends {
            point(&mut e.pos, FAR);
            num(&mut e.facing, -100.0, 100.0);
        }
    }
    let range = |v: &mut f32, r: std::ops::RangeInclusive<f32>| num(v, *r.start(), *r.end());
    for c in &mut map.cannons {
        point(&mut c.pos, FAR);
        num(&mut c.facing, -100.0, 100.0);
        range(&mut c.swing, limits::CANNON_SWING);
        range(&mut c.period, limits::CANNON_PERIOD);
        num(&mut c.phase, 0.0, 1.0);
        range(&mut c.power, limits::CANNON_POWER);
    }
    for b in &mut map.beams {
        point(&mut b.from, FAR);
        point(&mut b.to, FAR);
        range(&mut b.on, limits::BEAM_ON);
        num(&mut b.off, 0.0, *limits::BEAM_OFF.end());
        num(&mut b.phase, 0.0, 1.0);
        num(&mut b.spin, -limits::BEAM_SPIN, limits::BEAM_SPIN);
        range(&mut b.damage, limits::BEAM_DAMAGE);
    }
    for m in &mut map.magnets {
        point(&mut m.pos, FAR);
        range(&mut m.radius, limits::MAGNET_RADIUS);
        num(&mut m.pull, -*limits::MAGNET_PULL.end(), *limits::MAGNET_PULL.end());
        num(&mut m.flip, 0.0, *limits::MAGNET_FLIP.end());
        num(&mut m.phase, 0.0, 1.0);
    }
    let platforms = map.statics.len();
    let mut taken = BTreeSet::new();
    for p in &mut map.plates {
        point(&mut p.pos, FAR);
        num(&mut p.half.x, 0.05, 3.0);
        num(&mut p.half.y, 0.05, 3.0);
        num(&mut p.rot, -100.0, 100.0);
        range(&mut p.hold, limits::PLATE_HOLD);
        range(&mut p.travel, limits::PLATE_TRAVEL);
        // A platform obeys one button only.
        p.doors.retain(|d| (d.piece as usize) < platforms && taken.insert(d.piece));
        p.doors.iter_mut().for_each(|d| point(&mut d.offset, FAR));
    }
}
