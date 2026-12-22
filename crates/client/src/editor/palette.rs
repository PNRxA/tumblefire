//! What can be put on a map, and what it is like when it is new.

use super::model::{self, bounds, floor_under};
use std::f32::consts::PI;
use tumblefire_core::Vec2;
use tumblefire_core::maps::limits;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Make {
    Block,
    Ledge,
    Slope,
    Polygon,
    Bumper,
    IceBlock,
    Mover,
    Belt,
    Crumbler,
    Breakable,
    Crate,
    Barrel,
    Explosive,
    Boulder,
    Ball,
    Plank,
    Pane,
    Seesaw,
    Swing,
    WreckingBall,
    Windmill,
    Bridge,
    Lava,
    Spikes,
    Saw,
    Pad,
    Laser,
    Cannon,
    Button,
    Magnet,
    Wind,
    Gravity,
    Water,
    Portals,
    Spawn,
}

/// How an element is presented and handled. What a new one is like: [`Make::draft`]; what can be
/// set about it: [`super::fields`].
#[derive(Clone, Copy)]
pub struct Info {
    pub name: &'static str,
    pub blurb: &'static str,
    /// A drag gives it its size, as opposed to moving it.
    pub drawn_out: bool,
    /// It wants to stand on something.
    pub stands: bool,
}

pub const GROUPS: [(&str, &[Make]); 5] = {
    use Make::*;
    [
        (
            "GROUND",
            &[Block, Ledge, Slope, Polygon, Bumper, IceBlock, Mover, Belt, Crumbler, Breakable],
        ),
        ("THINGS", &[Crate, Barrel, Explosive, Boulder, Ball, Plank, Pane]),
        ("CONTRAPTIONS", &[Seesaw, Swing, WreckingBall, Windmill, Bridge]),
        ("TROUBLE", &[Lava, Spikes, Saw, Pad, Laser, Cannon, Button]),
        ("MAGIC", &[Wind, Gravity, Water, Portals, Magnet]),
    ]
};

impl Make {
    pub fn info(self) -> Info {
        let info = |name, blurb| Info { name, blurb, drawn_out: true, stands: false };
        let fixed = |i: Info| Info { drawn_out: false, ..i };
        let standing = |i: Info| Info { stands: true, ..i };
        match self {
            Make::Block => info("Block", "Solid ground. Drag to draw it."),
            Make::Ledge => info("Ledge", "Can be jumped through from below."),
            Make::Slope => info("Slope", "A ramp. Drag from its low end to its high end."),
            Make::Polygon => fixed(info("Shape", "Click corner after corner, then Enter.")),
            Make::Bumper => info("Bumper", "Bounces everybody away."),
            Make::IceBlock => info("Ice", "Ground without grip."),
            Make::Mover => info("Moving platform", "Travels back and forth. Drag its far end."),
            Make::Belt => info("Conveyor belt", "Carries along whatever stands on it."),
            Make::Crumbler => info("Crumbling platform", "Gives way soon after somebody lands."),
            Make::Breakable => info("Breakable block", "Can be shot to pieces, and comes back."),
            Make::Laser => info("Laser", "Burns whoever touches it. Drag from end to end."),
            Make::Cannon => info("Cannon", "Shoots whoever gets in. Drag to where it should aim."),
            Make::Button => standing(info(
                "Button",
                "Moves platforms while it is down. Drag from the button to its first platform.",
            )),
            Make::Magnet => info("Magnet", "Pulls everything, metal most. Drag to set its reach."),
            Make::Crate => standing(info("Crate", "Can be shoved, stacked and shot to bits.")),
            Make::Barrel => standing(fixed(info("Barrel", "Rolls."))),
            Make::Explosive => standing(fixed(info("Explosive barrel", "Do not shoot. Or do."))),
            Make::Boulder => standing(fixed(info("Boulder", "Heavy, and hurts whoever it hits."))),
            Make::Ball => standing(fixed(info("Beach ball", "Light and very bouncy."))),
            Make::Plank => info("Plank", "Long and light."),
            Make::Pane => standing(info("Glass pane", "Shatters.")),
            Make::Seesaw => standing(info("Seesaw", "A plank on a pin.")),
            Make::Swing => fixed(info("Swing", "A plank on two ropes.")),
            Make::WreckingBall => fixed(info("Wrecking ball", "A boulder on a rope.")),
            Make::Windmill => info("Windmill", "Two arms and a motor."),
            Make::Bridge => info("Rope bridge", "Drag from one end to the other."),
            Make::Lava => info("Lava", "Burns, and throws out whoever falls in."),
            Make::Spikes => info("Spikes", "Tall ones stand on walls, wide ones on floors."),
            Make::Saw => info("Saw", "Can travel, like platforms."),
            Make::Pad => standing(fixed(info("Bounce pad", "Drag the arrow to aim it."))),
            Make::Wind => info("Wind", "Pushes everything in an area, steadily or in gusts."),
            Make::Gravity => info("Gravity", "Weaker, stronger, or upside down."),
            Make::Water => info("Water", "To swim in. Light things float."),
            Make::Portals => {
                info("Portals", "In at one end, out at the other. Drag from here to there.")
            }
            Make::Spawn => {
                standing(fixed(info("Spawn point", "Where blobs start. Every map needs eight.")))
            }
        }
    }

    /// The name, if there is little space.
    pub fn caption(self) -> &'static str {
        match self {
            Make::Mover => "Mover",
            Make::Belt => "Belt",
            Make::Crumbler => "Crumbler",
            Make::Breakable => "Breakable",
            Make::Explosive => "Explosive",
            Make::Ball => "Ball",
            Make::Pane => "Glass",
            Make::WreckingBall => "Wrecker",
            Make::Bridge => "Bridge",
            Make::Pad => "Bouncer",
            _ => self.info().name,
        }
    }

    /// A new one at `b`, or drawn out from `a` to `b` if `dragged`.
    pub fn draft(self, map: &MapDef, a: Vec2, b: Vec2, dragged: bool) -> MapDef {
        let mut out = MapDef { theme: map.theme, half_size: map.half_size, ..Default::default() };
        let (lo, hi) = bounds(&[a, b]);
        // Position and size: drawn out, or as usual.
        let area = |w: f32, h: f32| {
            if dragged && self.info().drawn_out {
                let size = hi - lo;
                (lo.lerp(hi, 0.5), vec2(size.x.max(model::MIN_SIZE), size.y.max(model::MIN_SIZE)))
            } else {
                (b, vec2(w, h))
            }
        };
        // Flat things are as wide as drawn, whatever the hand did vertically.
        let flat = |w: f32, h: f32| {
            let (mid, size) = area(w, h);
            if dragged && self.info().drawn_out {
                let thick = if size.y > h * 2.5 { size.y } else { h };
                let mid = if thick == h { vec2(mid.x, a.y + h / 2.0) } else { mid };
                (mid, vec2(size.x.max(0.6), thick))
            } else {
                (mid, size)
            }
        };
        let block = |(mid, size): (Vec2, Vec2)| StaticDef::block(mid.x, mid.y, size.x, size.y);
        let round = |r: f32| {
            let (mid, size) = area(r * 2.0, r * 2.0);
            (mid, (size.x.max(size.y) / 2.0).clamp(0.2, 6.0))
        };
        let zone = |kind, w, h| {
            let (pos, size) = area(w, h);
            ZoneDef { kind, pos, half: size * 0.5 }
        };
        let hazard = |kind, shape, pos, dps, knockback| HazardDef {
            kind,
            shape,
            pos,
            rot: 0.0,
            damage_per_second: dps,
            knockback,
            motion: None,
        };
        let boxed = |size: Vec2| Shape::rect(size.x, size.y);
        match self {
            Make::Block => out.statics.push(block(area(4.0, 1.5))),
            Make::Ledge => out.statics.push(block(flat(4.0, 0.3)).one_way()),
            Make::Slope => {
                let (mid, size) = area(4.0, 1.5);
                let half = size * 0.5;
                // Rises in the direction of the drag.
                let up = if !dragged || (b.x - a.x) * (a.y - b.y) >= 0.0 { 1.0 } else { -1.0 };
                let mut points = vec![vec2(-half.x * up, half.y), vec2(half.x * up, -half.y), half];
                points[2].x *= up;
                if up < 0.0 {
                    points.reverse();
                }
                out.statics.push(StaticDef::new(Shape::Poly { points }, mid));
            }
            Make::Polygon => {}
            Make::Bumper => {
                let (mid, radius) = round(0.9);
                let ball = StaticDef::new(Shape::Ball { radius }, mid);
                out.statics.push(ball.surface(Surface::Rubber));
            }
            Make::IceBlock => out.statics.push(block(area(4.0, 1.0)).surface(Surface::Ice)),
            Make::Mover => {
                let offset = vec2(if b.x > 0.0 { -4.0 } else { 4.0 }, 0.0);
                let motion = MotionDef { offset, period: 6.0, phase: 0.0, spin: 0.0 };
                out.statics.push(block(flat(3.0, 0.3)).one_way().moving(motion));
            }
            Make::Belt => {
                let speed = if b.x > 0.0 { -3.5 } else { 3.5 };
                out.statics.push(block(flat(5.0, 0.6)).belt(speed));
            }
            Make::Crumbler => {
                out.statics.push(block(flat(3.0, 0.5)).one_way().crumbling(0.7, 3.5));
            }
            Make::Breakable => out.statics.push(block(area(1.4, 1.4)).brick(120.0, 8.0)),
            Make::Laser => {
                let (from, to) = if dragged {
                    let way = b - a;
                    let least = way.normalize_or(vec2(1.0, 0.0)) * *limits::BEAM_LENGTH.start();
                    (a, if way.length() < least.length() { a + least * 1.01 } else { b })
                } else {
                    (b - vec2(2.0, 0.0), b + vec2(2.0, 0.0))
                };
                let (on, off) = (2.0, 2.0);
                out.beams.push(BeamDef { from, to, on, off, phase: 0.0, spin: 0.0, damage: 30.0 });
            }
            Make::Cannon => {
                let inwards = if b.x > 0.0 { -PI * 0.75 } else { -PI * 0.25 };
                let facing = if dragged { (b - a).angle() } else { inwards };
                let pos = if dragged { a } else { b };
                let (swing, period, phase, power) = (0.0, 2.0, 0.0, 20.0);
                out.cannons.push(CannonDef { pos, facing, swing, period, phase, power });
            }
            Make::Button => {
                let half = vec2(0.75, 0.12);
                let floor = floor_under(map, a, 0.6, 0.6, &Default::default());
                let (pos, door) = if dragged {
                    (vec2(a.x, floor.map_or(a.y, |y| y - half.y)), b)
                } else {
                    (b, b - vec2(0.0, 3.5))
                };
                out.statics.push(StaticDef::block(door.x, door.y, 3.0, 0.4));
                let offset = vec2(if door.x > 0.0 { -3.0 } else { 3.0 }, 0.0);
                let doors = vec![DoorDef { piece: 0, offset }];
                out.plates.push(PlateDef { pos, half, rot: 0.0, hold: 1.0, travel: 0.6, doors });
            }
            Make::Magnet => {
                let (pos, radius) = if dragged { (a, a.distance(b)) } else { (b, 4.0) };
                let radius = radius.clamp(1.5, *limits::MAGNET_RADIUS.end());
                let (pull, flip, phase) = (24.0, 0.0, 0.0);
                out.magnets.push(MagnetDef { pos, radius, pull, flip, phase });
            }
            Make::Crate => {
                let (mid, size) = area(1.0, 1.0);
                let hp = (110.0 * size.x.max(size.y)).clamp(1.0, 5000.0).round();
                let size = vec2(size.x.min(6.0), size.y.min(6.0));
                out.props.push(PropDef::new(PropKind::Crate, boxed(size), mid).density(0.7).hp(hp));
            }
            Make::Barrel | Make::Explosive => {
                let (kind, hp) = match self {
                    Make::Barrel => (PropKind::Barrel, 140.0),
                    _ => (PropKind::ExplosiveBarrel, 40.0),
                };
                let barrel = PropDef::new(kind, Shape::rect(0.8, 1.05), b);
                out.props.push(barrel.density(0.9).hp(hp));
            }
            Make::Boulder => {
                let shape = Shape::Ball { radius: 0.75 };
                out.props.push(PropDef::new(PropKind::Boulder, shape, b).density(2.2));
            }
            Make::Ball => {
                let ball = PropDef::new(PropKind::Boulder, Shape::Ball { radius: 0.55 }, b);
                out.props.push(ball.material(Material::Rubber).density(0.8));
            }
            Make::Plank => {
                let (mid, size) = flat(4.0, 0.35);
                out.props.push(plank(mid, size.x));
            }
            Make::Pane => {
                let (mid, size) = area(0.3, 1.9);
                let size = vec2(size.x.min(12.0), size.y.min(12.0));
                let pane = PropDef::new(PropKind::Plank, boxed(size), mid);
                out.props.push(pane.material(Material::Glass).density(1.0).hp(12.0));
            }
            Make::Seesaw => {
                let (mid, size) = flat(6.0, 0.35);
                out.props.push(plank(mid, size.x));
                let kind = JointKind::Hinge { limits: Some((-0.4, 0.4)), motor: None };
                out.joints.push(joint(BodyRef::World, mid, 0, Vec2::ZERO, kind));
            }
            Make::Swing => {
                out.props.push(plank(b, 3.6));
                for x in [-1.6, 1.6] {
                    let from = ceiling(map, b + vec2(x, 0.0));
                    let kind = JointKind::Rope { length: from.distance(b + vec2(x, 0.0)) };
                    out.joints.push(joint(BodyRef::World, from, 0, vec2(x, 0.0), kind));
                }
            }
            Make::WreckingBall => {
                let shape = Shape::Ball { radius: 0.8 };
                out.props.push(PropDef::new(PropKind::Boulder, shape, b).density(2.2));
                let from = ceiling(map, b);
                let kind = JointKind::Rope { length: from.distance(b) };
                out.joints.push(joint(BodyRef::World, from, 0, Vec2::ZERO, kind));
            }
            Make::Windmill => {
                let (mid, arm) = round(2.4);
                let arm = arm.max(0.6);
                for rot in [0.3, 0.3 + PI / 2.0] {
                    let blade = PropDef::new(PropKind::Spinner, Shape::rect(arm * 2.0, 0.4), mid);
                    out.props.push(blade.density(1.2).material(Material::Wood).rotated(rot));
                }
                let speed = if mid.x > 0.0 { -1.2 } else { 1.2 };
                let motor = Some(MotorDef { speed, max_torque: 900.0 });
                let hinge = JointKind::Hinge { limits: None, motor };
                out.joints.push(joint(BodyRef::World, mid, 0, Vec2::ZERO, hinge));
                let weld = joint(BodyRef::Prop(0), Vec2::ZERO, 1, Vec2::ZERO, JointKind::Weld);
                out.joints.push(weld);
            }
            Make::Bridge => {
                let (from, to) = if dragged && a.distance(b) > 1.5 {
                    if a.x <= b.x { (a, b) } else { (b, a) }
                } else {
                    (b - vec2(3.5, 0.0), b + vec2(3.5, 0.0))
                };
                bridge(&mut out, from, to);
            }
            Make::Lava => {
                let (mid, size) = area(5.0, 1.5);
                out.hazards.push(hazard(HazardKind::Lava, boxed(size), mid, 70.0, 18.0));
            }
            Make::Spikes => {
                let (mid, size) = area(2.0, 0.4);
                out.hazards.push(hazard(HazardKind::Spikes, boxed(size), mid, 40.0, 12.0));
            }
            Make::Saw => {
                let (mid, radius) = round(1.0);
                let saw = hazard(HazardKind::Saw, Shape::Ball { radius }, mid, 70.0, 17.0);
                let motion = MotionDef { offset: Vec2::ZERO, period: 0.0, phase: 0.0, spin: 9.0 };
                out.hazards.push(HazardDef { motion: Some(motion), ..saw });
            }
            Make::Pad => out.bounce_pads.push(BouncePadDef {
                pos: b,
                half: vec2(0.8, 0.14),
                rot: 0.0,
                launch: vec2(0.0, -19.0),
            }),
            Make::Wind => {
                let kind = ZoneKind::Wind { push: vec2(0.0, -44.0), gust: 0.0 };
                out.zones.push(zone(kind, 3.0, 6.0));
            }
            Make::Gravity => out.zones.push(zone(ZoneKind::Gravity { scale: -1.0 }, 4.0, 6.0)),
            Make::Water => out.zones.push(zone(ZoneKind::Water, 8.0, 3.0)),
            Make::Portals => {
                let (from, to) = if dragged && a.distance(b) > limits::PORTAL_GAP {
                    (a, b)
                } else {
                    (b - vec2(3.0, 0.0), b + vec2(3.0, 0.0))
                };
                // Towards each other.
                let right = from.x <= to.x;
                let end = |pos, right| PortalEnd { pos, facing: if right { 0.0 } else { PI } };
                let ends = [end(from, right), end(to, !right)];
                out.portals.push(PortalDef { ends, half: 1.25 });
            }
            Make::Spawn => out.spawns.push(b),
        }
        out
    }
}

fn plank(at: Vec2, w: f32) -> PropDef {
    let w = w.clamp(0.6, 15.0);
    PropDef::new(PropKind::Plank, Shape::rect(w, 0.35), at).density(0.8)
}

fn joint(a: BodyRef, anchor_a: Vec2, b: u16, anchor_b: Vec2, kind: JointKind) -> JointDef {
    JointDef { a, b: BodyRef::Prop(b), anchor_a, anchor_b, kind, collide: false }
}

/// Where a rope from here upwards would end: at the next platform, or the top of the arena.
fn ceiling(map: &MapDef, from: Vec2) -> Vec2 {
    let top = -map.half_size.y;
    let mut best = vec2(from.x, top.min(from.y - 1.0));
    for (i, _) in map.statics.iter().enumerate() {
        let points = model::outline(map, model::Item::Static(i));
        for (k, &a) in points.iter().enumerate() {
            let b = points[(k + 1) % points.len()];
            if (a.x > from.x) != (b.x > from.x) {
                let y = a.y + (b.y - a.y) * (from.x - a.x) / (b.x - a.x);
                if y < from.y - 0.8 && y > best.y {
                    best.y = y;
                }
            }
        }
    }
    best
}

fn bridge(out: &mut MapDef, from: Vec2, to: Vec2) {
    let span = from.distance(to);
    let n = ((span / 1.45).round() as u16).clamp(2, 12);
    let sag = span * 0.1;
    let point = |i: u16| {
        let t = i as f32 / n as f32;
        from.lerp(to, t) + vec2(0.0, sag * 4.0 * t * (1.0 - t))
    };
    let hinge = JointKind::Hinge { limits: None, motor: None };
    let mut previous = (BodyRef::World, from);
    for i in 0..n {
        let (a, b) = (point(i), point(i + 1));
        let half = a.distance(b) / 2.0;
        let shape = Shape::rect((half * 2.0 - 0.08).clamp(0.2, 15.0), 0.26);
        let board = PropDef::new(PropKind::Plank, shape, a.lerp(b, 0.5));
        out.props.push(board.density(1.6).rotated((b - a).angle()).hp(110.0));
        out.joints.push(joint(previous.0, previous.1, i, vec2(-half, 0.0), hinge));
        previous = (BodyRef::Prop(i), vec2(half, 0.0));
    }
    out.joints.push(joint(BodyRef::World, to, n - 1, previous.1, hinge));
}

/// By how much to lower or raise a new or dragged part so that it stands on the floor below.
pub fn rest_on_floor(map: &MapDef, part: &MapDef, skip: &model::Selection) -> Option<f32> {
    const REACH: f32 = 0.6;
    let items = model::all(part);
    // Spawn points hover a little.
    let gap = if part.spawns.is_empty() { 0.01 } else { 0.12 };
    let (lo, hi) =
        model::bounds_of(part, items.iter().filter(|i| !matches!(i, model::Item::Joint(_))))?;
    let foot = vec2((lo.x + hi.x) / 2.0, hi.y);
    let floor = floor_under(map, foot, REACH, REACH, skip)?;
    Some(floor - gap - foot.y)
}

/// All themes there are, asked from the core so that new ones show up by themselves.
pub fn themes() -> Vec<Theme> {
    (0..64u8).map_while(|i| decode(&[i]).ok()).collect()
}

/// A new map: a floor, a ledge, and somewhere to start.
pub fn blank() -> MapDef {
    let mut map = MapDef {
        name: "New Map".into(),
        theme: Theme::Meadow,
        half_size: vec2(16.0, 9.0),
        kill_margin: 1.5,
        ..Default::default()
    };
    map.statics.push(StaticDef::block(0.0, 7.0, 24.0, 3.0));
    map.statics.push(StaticDef::block(0.0, 2.15, 6.0, 0.3).one_way());
    for x in [1.5, 4.5, 7.5, 10.5] {
        map.spawns.extend([vec2(-x, 4.88), vec2(x, 4.88)]);
    }
    map
}

/// Spawn points where there is room: up to `n` more, as far from each other as possible, in
/// mirrored pairs if asked to.
pub fn find_spawns(map: &MapDef, n: usize, mirror: bool) -> Vec<Vec2> {
    let mut candidates = vec![];
    for (i, s) in map.statics.iter().enumerate() {
        if s.crumble.is_some() || s.motion.is_some() || model::door_of(map, i).is_some() {
            continue;
        }
        let (lo, hi) = bounds(&model::outline(map, model::Item::Static(i)));
        let steps = ((hi.x - lo.x - 0.8) / 0.8).max(0.0) as i32;
        for k in 0..=steps {
            let x = if steps == 0 {
                (lo.x + hi.x) / 2.0
            } else {
                lo.x + 0.5 + (hi.x - lo.x - 1.0) * k as f32 / steps as f32
            };
            if let Some(y) = floor_under(map, vec2(x, lo.y), 0.1, hi.y - lo.y, &Default::default())
            {
                candidates.push(vec2(x, y - BLOB_GAP));
            }
        }
    }
    // Ask those who know which of them are any good.
    let fine: Vec<Vec2> = candidates
        .into_iter()
        .filter(|&p| {
            // Nobody wants to be whisked away at once.
            let ends = map.portals.iter().flat_map(|q| q.ends.iter().map(|e| (e.pos, q.half)));
            let pads = map.bounce_pads.iter().map(|b| (b.pos, b.half.x));
            let cannons = map.cannons.iter().map(|c| (c.pos, CannonDef::REACH));
            if ends.chain(pads).chain(cannons).any(|(at, half)| at.distance(p) < half + 0.8) {
                return false;
            }
            let burns = |b: &BeamDef| {
                let turns = b.spin != 0.0 && b.from.distance(p) < b.from.distance(b.to) + 0.8;
                turns || model::distance_to_line(b.from, b.to, p) < 0.8
            };
            if map.beams.iter().any(burns) {
                return false;
            }
            let mut probe = map.clone();
            probe.joints.clear();
            probe.spawns = vec![p];
            let bad = |e: &tumblefire_core::maps::MapError| {
                matches!(e.part, tumblefire_core::maps::MapPart::Spawn(_))
            };
            !tumblefire_core::maps::problems(&probe).iter().any(bad)
        })
        .collect();
    let mut taken = map.spawns.clone();
    let mut out: Vec<Vec2> = vec![];
    while out.len() < n {
        let room = |p: Vec2| {
            let image = if mirror { 2.0 * p.x.abs() } else { 99.0 };
            let others = taken.iter().chain(&out).map(|o| o.distance(p));
            others.fold(99.0, f32::min).min(image)
        };
        let best = fine.iter().copied().max_by(|a, b| room(*a).total_cmp(&room(*b)));
        let Some(best) = best.filter(|&p| room(p) >= limits::SPAWN_GAP + 0.05) else { break };
        out.push(best);
        let image = vec2(-best.x, best.y);
        if mirror && fine.iter().any(|p| p.distance(image) < 0.1) && out.len() < n {
            out.push(image);
        }
        taken.push(best);
    }
    out
}
const BLOB_GAP: f32 = model::BLOB + 0.12;
