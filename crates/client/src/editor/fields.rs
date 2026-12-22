//! What can be set about the selected elements: a list of fields that the property panel shows
//! as they come. Several elements have the fields that all of them have in common.

use super::model::{self, Item, Selection};
use tumblefire_core::Vec2;
use tumblefire_core::maps::limits;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Id {
    X,
    Y,
    Width,
    Height,
    Radius,
    Angle,
    // platforms
    Surface,
    OneWay,
    Belt,
    Crumbles,
    CrumbleDelay,
    CrumbleGone,
    // platforms and hazards
    Travels,
    TravelX,
    TravelY,
    Period,
    Phase,
    Spin,
    // props
    PropKind,
    Material,
    Density,
    Breaks,
    Health,
    // hazards
    HazardKind,
    Damage,
    Knockback,
    // pads
    LaunchSpeed,
    LaunchAngle,
    // zones
    ZoneKind,
    WindSpeed,
    WindAngle,
    Gusts,
    GustTime,
    Gravity,
    // portals
    Opening,
    // breakable blocks
    Returns,
    Back,
    // platforms that a button moves
    Wired,
    DoorX,
    DoorY,
    // buttons
    Hold,
    DoorTime,
    // cannons
    Swing,
    Power,
    // lasers
    Length,
    On,
    Blinks,
    Off,
    // magnets
    Pull,
    Pushes,
    Flips,
    FlipTime,
    // joints
    JointKind,
    RopeLength,
    Limited,
    LimitLow,
    LimitHigh,
    Motor,
    MotorSpeed,
    Torque,
    Collide,
}

/// What a value is, and how to ask for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Number { min: f32, max: f32, step: f32, unit: &'static str },
    Switch,
    Choice(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Number(f32),
    Switch(bool),
    Choice(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub id: Id,
    pub label: &'static str,
    pub kind: Kind,
    /// `None` if the selected elements differ.
    pub value: Option<Value>,
}

const SURFACES: [Surface; 3] = [Surface::Normal, Surface::Ice, Surface::Rubber];
const PROPS: [PropKind; 7] = [
    PropKind::Crate,
    PropKind::Barrel,
    PropKind::ExplosiveBarrel,
    PropKind::Plank,
    PropKind::Boulder,
    PropKind::Spinner,
    PropKind::ChainLink,
];
const MATERIALS: [Material; 6] = [
    Material::Wood,
    Material::Metal,
    Material::Stone,
    Material::Glass,
    Material::Ice,
    Material::Rubber,
];
const HAZARDS: [HazardKind; 3] = [HazardKind::Lava, HazardKind::Saw, HazardKind::Spikes];

/// Where in a list something is.
fn at<T: PartialEq>(list: &[T], x: T) -> Value {
    Value::Choice(list.iter().position(|y| *y == x).unwrap_or(0))
}
fn number(min: f32, max: f32, step: f32, unit: &'static str) -> Kind {
    Kind::Number { min, max, step, unit }
}
fn degrees(a: f32) -> Value {
    Value::Number(model::wrap(a).to_degrees())
}

/// The fields of one element.
fn of(map: &MapDef, item: Item) -> Vec<Field> {
    use Value::{Number, Switch};
    let mut out: Vec<Field> = vec![];
    let mut add = |id, label, kind, value| out.push(Field { id, label, kind, value: Some(value) });
    let reach = map.half_size + vec2(6.0, 6.0);
    let (x, y) = (number(-reach.x, reach.x, 0.1, "m"), number(-reach.y, reach.y, 0.1, "m"));
    let angle = number(-180.0, 180.0, 1.0, "°");
    let (pos, rot) = model::pose(map, item);
    if !matches!(item, Item::Joint(_)) {
        add(Id::X, "X", x, Number(pos.x));
        // The other way round from how it is stored: up is more.
        add(Id::Y, "Height", y, Number(-pos.y));
    }
    let widest = map.half_size.x.max(map.half_size.y) * 2.0 + 12.0;
    let size = |max: f32| number(0.1, max, 0.1, "m");
    let sized =
        |add: &mut dyn FnMut(Id, &'static str, Kind, Value), shape: &Shape, max: f32| match shape {
            Shape::Ball { radius } => {
                add(Id::Radius, "Radius", number(0.1, max / 2.0, 0.05, "m"), Number(*radius))
            }
            _ => {
                let half = model::half_size(map, item);
                add(Id::Width, "Width", size(max), Number(half.x * 2.0));
                add(Id::Height, "Thickness", size(max), Number(half.y * 2.0));
            }
        };
    let turned = |shape: &Shape, motion: Option<MotionDef>| {
        !matches!(shape, Shape::Ball { .. }) || motion.is_some_and(|m| m.spin != 0.0)
    };
    let travels = |add: &mut dyn FnMut(Id, &'static str, Kind, Value),
                   motion: Option<MotionDef>| {
        let going = motion.is_some_and(|m| m.period > 0.0);
        add(Id::Travels, "Travels", Kind::Switch, Switch(going));
        let m = motion.unwrap_or(STILL);
        if going {
            let (w, h) = (map.half_size.x * 2.0, map.half_size.y * 2.0);
            add(Id::TravelX, "Sideways", number(-w, w, 0.1, "m"), Number(m.offset.x));
            add(Id::TravelY, "Upwards", number(-h, h, 0.1, "m"), Number(-m.offset.y));
            add(Id::Period, "Round trip", number(0.5, 60.0, 0.1, "s"), Number(m.period));
            add(Id::Phase, "Head start", number(0.0, 100.0, 5.0, "%"), Number(m.phase * 100.0));
        }
        add(Id::Spin, "Spins", number(-12.0, 12.0, 0.1, "/s"), Number(m.spin));
    };
    match item {
        Item::Static(i) => {
            let s = &map.statics[i];
            sized(&mut add, &s.shape, widest);
            if turned(&s.shape, None) {
                add(Id::Angle, "Angle", angle, degrees(rot));
            }
            let kinds = Kind::Choice(&["Normal", "Ice", "Rubber"]);
            add(Id::Surface, "Surface", kinds, at(&SURFACES, s.surface));
            add(Id::OneWay, "Jump-through", Kind::Switch, Switch(s.one_way));
            let speed = number(-limits::BELT, limits::BELT, 0.1, "m/s");
            add(Id::Belt, "Belt speed", speed, Number(s.belt));
            // One that a button moves does nothing else, and only one that stays can break.
            if let Some((p, d)) = model::door_of(map, i) {
                let to = map.plates[p].doors[d].offset;
                let (w, h) = (map.half_size.x * 2.0, map.half_size.y * 2.0);
                add(Id::Wired, "Has a button", Kind::Switch, Switch(true));
                add(Id::DoorX, "Sideways", number(-w, w, 0.1, "m"), Number(to.x));
                add(Id::DoorY, "Upwards", number(-h, h, 0.1, "m"), Number(-to.y));
                return out;
            }
            if s.crumble.is_none() && s.motion.is_none() {
                add(Id::Breaks, "Breakable", Kind::Switch, Switch(s.brick.is_some()));
            }
            if let Some(b) = s.brick {
                add(Id::Health, "Health", number(1.0, 2000.0, 5.0, "hp"), Number(b.hp));
                add(Id::Returns, "Comes back", Kind::Switch, Switch(b.back > 0.0));
                if b.back > 0.0 {
                    add(Id::Back, "Back after", number(1.0, 30.0, 0.5, "s"), Number(b.back));
                }
                return out;
            }
            add(Id::Crumbles, "Crumbles", Kind::Switch, Switch(s.crumble.is_some()));
            if let Some(c) = s.crumble {
                add(Id::CrumbleDelay, "Holds for", number(0.1, 5.0, 0.1, "s"), Number(c.delay));
                add(Id::CrumbleGone, "Back after", number(0.5, 20.0, 0.1, "s"), Number(c.gone));
            }
            travels(&mut add, s.motion);
        }
        Item::Prop(i) => {
            let p = &map.props[i];
            sized(&mut add, &p.shape, 16.0);
            add(Id::Angle, "Angle", angle, degrees(rot));
            let kinds =
                &["Crate", "Barrel", "Explosive", "Plank", "Boulder", "Blade", "Chain"] as &[_];
            add(Id::PropKind, "Kind", Kind::Choice(kinds), at(&PROPS, p.kind));
            let kinds = &["Wood", "Metal", "Stone", "Glass", "Ice", "Rubber"] as &[_];
            add(Id::Material, "Made of", Kind::Choice(kinds), at(&MATERIALS, p.material));
            add(Id::Density, "Heaviness", number(0.1, 10.0, 0.1, ""), Number(p.density));
            add(Id::Breaks, "Breakable", Kind::Switch, Switch(p.hp.is_some()));
            if let Some(hp) = p.hp {
                add(Id::Health, "Health", number(1.0, 5000.0, 5.0, "hp"), Number(hp));
            }
        }
        Item::Hazard(i) => {
            let h = &map.hazards[i];
            sized(&mut add, &h.shape, widest);
            if turned(&h.shape, None) {
                add(Id::Angle, "Angle", angle, degrees(rot));
            }
            let kinds = Kind::Choice(&["Lava", "Saw", "Spikes"]);
            add(Id::HazardKind, "Kind", kinds, at(&HAZARDS, h.kind));
            let damage = number(0.0, 1000.0, 5.0, "hp/s");
            add(Id::Damage, "Damage", damage, Number(h.damage_per_second));
            let shove = number(0.0, 30.0, 0.5, "m/s");
            add(Id::Knockback, "Throws off", shove, Number(h.knockback));
            travels(&mut add, h.motion);
        }
        Item::Pad(i) => {
            let p = &map.bounce_pads[i];
            add(Id::Width, "Width", size(12.0), Number(p.half.x * 2.0));
            add(Id::Height, "Thickness", size(12.0), Number(p.half.y * 2.0));
            add(Id::Angle, "Angle", angle, degrees(rot));
            let speed = number(4.0, 40.0, 0.5, "m/s");
            add(Id::LaunchSpeed, "Launches at", speed, Number(p.launch.length()));
            add(Id::LaunchAngle, "Towards", angle, degrees(heading(p.launch)));
        }
        Item::Spawn(_) => {}
        Item::Cannon(i) => {
            let c = &map.cannons[i];
            add(Id::Angle, "Points", angle, degrees(rot));
            add(Id::Swing, "Swings by", number(0.0, 90.0, 1.0, "°"), Number(c.swing.to_degrees()));
            add(Id::Power, "Power", number(8.0, 36.0, 0.5, "m/s"), Number(c.power));
            add(Id::Period, "Fires every", number(0.8, 6.0, 0.1, "s"), Number(c.period));
            add(Id::Phase, "Head start", number(0.0, 100.0, 5.0, "%"), Number(c.phase * 100.0));
        }
        Item::Beam(i) => {
            let b = &map.beams[i];
            let longest = *limits::BEAM_LENGTH.end();
            let length = number(0.5, longest, 0.1, "m");
            add(Id::Length, "Length", length, Number(b.from.distance(b.to)));
            add(Id::Angle, "Angle", angle, degrees(rot));
            add(Id::Damage, "Damage", number(1.0, 200.0, 5.0, "hp"), Number(b.damage));
            let spin = number(-limits::BEAM_SPIN, limits::BEAM_SPIN, 0.1, "/s");
            add(Id::Spin, "Spins", spin, Number(b.spin));
            add(Id::Blinks, "Blinks", Kind::Switch, Switch(b.off > 0.0));
            if b.off > 0.0 {
                add(Id::On, "On for", number(0.3, 20.0, 0.1, "s"), Number(b.on));
                add(Id::Off, "Off for", number(1.0, 20.0, 0.1, "s"), Number(b.off));
                add(Id::Phase, "Head start", number(0.0, 100.0, 5.0, "%"), Number(b.phase * 100.0));
            }
        }
        Item::Magnet(i) => {
            let m = &map.magnets[i];
            add(Id::Radius, "Reach", number(1.0, 12.0, 0.1, "m"), Number(m.radius));
            add(Id::Pull, "Strength", number(4.0, 45.0, 1.0, "m/s²"), Number(m.pull.abs()));
            add(Id::Pushes, "Pushes away", Kind::Switch, Switch(m.pull < 0.0));
            add(Id::Flips, "Changes", Kind::Switch, Switch(m.flip > 0.0));
            if m.flip > 0.0 {
                add(Id::FlipTime, "Every", number(1.0, 20.0, 0.5, "s"), Number(m.flip));
                add(Id::Phase, "Head start", number(0.0, 100.0, 5.0, "%"), Number(m.phase * 100.0));
            }
        }
        Item::Plate(i) => {
            let p = &map.plates[i];
            add(Id::Width, "Width", size(6.0), Number(p.half.x * 2.0));
            add(Id::Height, "Thickness", size(6.0), Number(p.half.y * 2.0));
            add(Id::Angle, "Angle", angle, degrees(rot));
            add(Id::Hold, "Stays down", number(0.0, 15.0, 0.5, "s"), Number(p.hold));
            add(Id::DoorTime, "They take", number(0.2, 5.0, 0.1, "s"), Number(p.travel));
        }
        Item::Zone(i) => {
            let z = &map.zones[i];
            add(Id::Width, "Width", size(widest), Number(z.half.x * 2.0));
            add(Id::Height, "Thickness", size(widest), Number(z.half.y * 2.0));
            let kind = match z.kind {
                ZoneKind::Wind { .. } => 0,
                ZoneKind::Gravity { .. } => 1,
                ZoneKind::Water => 2,
            };
            let kinds = Kind::Choice(&["Wind", "Gravity", "Water"]);
            add(Id::ZoneKind, "Kind", kinds, Value::Choice(kind));
            match z.kind {
                ZoneKind::Wind { push, gust } => {
                    let speed = number(0.0, limits::WIND, 1.0, "m/s²");
                    add(Id::WindSpeed, "Strength", speed, Number(push.length()));
                    add(Id::WindAngle, "Towards", angle, degrees(heading(push)));
                    add(Id::Gusts, "In gusts", Kind::Switch, Switch(gust > 0.0));
                    if gust > 0.0 {
                        let time = number(1.0, 20.0, 0.5, "s");
                        add(Id::GustTime, "Every", time, Number(gust));
                    }
                }
                ZoneKind::Gravity { scale } => {
                    let range = number(-150.0, 200.0, 5.0, "%");
                    add(Id::Gravity, "Gravity", range, Number(scale * 100.0));
                }
                ZoneKind::Water => {}
            }
        }
        Item::End(i, _) => {
            add(Id::Angle, "Faces", angle, degrees(rot));
            let range = number(1.4, 6.0, 0.1, "m");
            add(Id::Opening, "Opening", range, Number(map.portals[i].half * 2.0));
        }
        Item::Joint(i) => {
            let j = &map.joints[i];
            let kind = match j.kind {
                JointKind::Hinge { .. } => 0,
                JointKind::Rope { .. } => 1,
                JointKind::Weld => 2,
            };
            let kinds = Kind::Choice(&["Pin", "Rope", "Glue"]);
            add(Id::JointKind, "Kind", kinds, Value::Choice(kind));
            match j.kind {
                JointKind::Hinge { limits, motor } => {
                    add(Id::Limited, "Limited", Kind::Switch, Switch(limits.is_some()));
                    if let Some((lo, hi)) = limits {
                        let range = number(-180.0, 180.0, 1.0, "°");
                        add(Id::LimitLow, "From", range, Number(lo.to_degrees()));
                        add(Id::LimitHigh, "To", range, Number(hi.to_degrees()));
                    }
                    add(Id::Motor, "Motor", Kind::Switch, Switch(motor.is_some()));
                    if let Some(m) = motor {
                        let speed = number(-12.0, 12.0, 0.1, "/s");
                        add(Id::MotorSpeed, "Speed", speed, Number(m.speed));
                        let torque = number(0.0, 5000.0, 50.0, "");
                        add(Id::Torque, "Strength", torque, Number(m.max_torque));
                    }
                }
                JointKind::Rope { length } => {
                    let range = number(0.1, 60.0, 0.1, "m");
                    add(Id::RopeLength, "Length", range, Number(length));
                }
                JointKind::Weld => {}
            }
            add(Id::Collide, "Bump each other", Kind::Switch, Switch(j.collide));
        }
    }
    out
}

const STILL: MotionDef = MotionDef { offset: Vec2::ZERO, period: 0.0, phase: 0.0, spin: 0.0 };

/// Directions are shown with 0 for upwards, clockwise.
fn heading(v: Vec2) -> f32 {
    if v.length() < 1e-3 { 0.0 } else { v.angle() + std::f32::consts::FRAC_PI_2 }
}
fn towards(degrees: f32, length: f32) -> Vec2 {
    Vec2::from_angle(degrees.to_radians() - std::f32::consts::FRAC_PI_2) * length
}

/// The fields that all selected elements have.
pub fn fields(map: &MapDef, sel: &Selection) -> Vec<Field> {
    let mut items = sel.iter().filter(|&&i| model::exists(map, i));
    let Some(&first) = items.next() else { return vec![] };
    let mut out = of(map, first);
    for &item in items {
        let other = of(map, item);
        out.retain_mut(|f| {
            let Some(o) = other.iter().find(|o| o.id == f.id && o.label == f.label) else {
                return false;
            };
            let same = match (f.value, o.value) {
                (Some(Value::Number(a)), Some(Value::Number(b))) => (a - b).abs() < 1e-3,
                (a, b) => a == b,
            };
            if !same {
                f.value = None;
            }
            true
        });
    }
    out
}

/// Scales a shape to a new full size.
pub fn resize(shape: &mut Shape, w: Option<f32>, h: Option<f32>) {
    match shape {
        Shape::Ball { radius } => {
            if let Some(d) = w.or(h) {
                *radius = d / 2.0;
            }
        }
        Shape::Box { half } => {
            half.x = w.map_or(half.x, |w| w / 2.0);
            half.y = h.map_or(half.y, |h| h / 2.0);
        }
        Shape::Poly { points } => {
            let (lo, hi) = model::bounds(points);
            let (size, mid) = (hi - lo, lo.lerp(hi, 0.5));
            let k = vec2(
                w.map_or(1.0, |w| w / size.x.max(0.01)),
                h.map_or(1.0, |h| h / size.y.max(0.01)),
            );
            for p in points {
                *p = vec2(mid.x + (p.x - mid.x) * k.x, mid.y + (p.y - mid.y) * k.y);
            }
        }
    }
}

/// Sets one field of all these elements that have it. Numbers are kept in range.
pub fn set(map: &mut MapDef, items: &Selection, id: Id, value: Value) {
    for &item in items {
        let Some(field) = of(map, item).into_iter().find(|f| f.id == id) else { continue };
        let value = match (field.kind, value) {
            (Kind::Number { min, max, .. }, Value::Number(v)) if v.is_finite() => {
                Value::Number(v.clamp(min, max))
            }
            (Kind::Switch, Value::Switch(_)) => value,
            (Kind::Choice(names), Value::Choice(i)) if i < names.len() => value,
            _ => continue,
        };
        set_one(map, item, id, value);
    }
}

fn set_one(map: &mut MapDef, item: Item, id: Id, value: Value) {
    let v = if let Value::Number(v) = value { v } else { 0.0 };
    let on = value == Value::Switch(true);
    let choice = if let Value::Choice(i) = value { i } else { 0 };
    match id {
        Id::X | Id::Y => {
            let (pos, _) = model::pose(map, item);
            let to = if id == Id::X { vec2(v, pos.y) } else { vec2(pos.x, -v) };
            return model::translate(map, &[item].into(), to - pos);
        }
        Id::Angle => {
            let (pos, rot) = model::pose(map, item);
            return model::rotate(map, &[item].into(), pos, v.to_radians() - rot);
        }
        Id::Wired | Id::DoorX | Id::DoorY => {
            let Item::Static(i) = item else { return };
            let Some((p, d)) = model::door_of(map, i) else { return };
            let doors = &mut map.plates[p].doors;
            match id {
                Id::DoorX => doors[d].offset.x = v,
                Id::DoorY => doors[d].offset.y = -v,
                _ if !on => drop(doors.remove(d)),
                _ => {}
            }
            return;
        }
        _ => {}
    }
    let (w, h) = ((id == Id::Width).then_some(v), (id == Id::Height).then_some(v));
    let sized = matches!(id, Id::Width | Id::Height);
    let move_it = |motion: &mut Option<MotionDef>| {
        let mut m = motion.unwrap_or(STILL);
        match id {
            Id::Travels if on => {
                m.period = 6.0;
                if m.offset.length() < 0.1 {
                    m.offset = vec2(4.0, 0.0);
                }
            }
            Id::Travels => (m.period, m.offset) = (0.0, Vec2::ZERO),
            Id::TravelX => m.offset.x = v,
            Id::TravelY => m.offset.y = -v,
            Id::Period => m.period = v,
            Id::Phase => m.phase = v / 100.0,
            Id::Spin => m.spin = v,
            _ => return,
        }
        *motion = (m.period != 0.0 || m.spin != 0.0).then_some(m);
    };
    match item {
        Item::Static(i) => {
            let s = &mut map.statics[i];
            match id {
                Id::Radius => s.shape = Shape::Ball { radius: v },
                _ if sized => resize(&mut s.shape, w, h),
                Id::Surface => s.surface = SURFACES[choice],
                Id::OneWay => s.one_way = on,
                Id::Belt => s.belt = v,
                Id::Crumbles => {
                    s.crumble = on.then_some(CrumbleDef { delay: 0.7, gone: 3.5 });
                }
                Id::Breaks => s.brick = on.then_some(BrickDef { hp: 120.0, back: 8.0 }),
                Id::Health | Id::Returns | Id::Back => {
                    if let Some(b) = &mut s.brick {
                        match id {
                            Id::Health => b.hp = v,
                            Id::Back => b.back = v,
                            _ => b.back = if on { 8.0 } else { 0.0 },
                        }
                    }
                }
                Id::CrumbleDelay | Id::CrumbleGone => {
                    if let Some(c) = &mut s.crumble {
                        *(if id == Id::CrumbleDelay { &mut c.delay } else { &mut c.gone }) = v;
                    }
                }
                _ => move_it(&mut s.motion),
            }
        }
        Item::Prop(i) => {
            let p = &mut map.props[i];
            match id {
                Id::Radius => p.shape = Shape::Ball { radius: v },
                _ if sized => resize(&mut p.shape, w, h),
                Id::PropKind => p.kind = PROPS[choice],
                Id::Material => p.material = MATERIALS[choice],
                Id::Density => p.density = v,
                Id::Breaks => p.hp = on.then_some(110.0),
                Id::Health => p.hp = Some(v),
                _ => {}
            }
        }
        Item::Hazard(i) => {
            let hz = &mut map.hazards[i];
            match id {
                Id::Radius => hz.shape = Shape::Ball { radius: v },
                _ if sized => resize(&mut hz.shape, w, h),
                Id::HazardKind => {
                    hz.kind = HAZARDS[choice];
                    // Saws are round, and nothing else looks good that way.
                    let half = model::bounds(&model::shape_points(&hz.shape));
                    let half = (half.1 - half.0) * 0.5;
                    let ball = matches!(hz.shape, Shape::Ball { .. });
                    if hz.kind == HazardKind::Saw && !ball {
                        hz.shape = Shape::Ball { radius: half.x.min(half.y).max(0.3) };
                    } else if hz.kind == HazardKind::Lava && ball {
                        hz.shape = Shape::Box { half };
                    }
                }
                Id::Damage => hz.damage_per_second = v,
                Id::Knockback => hz.knockback = v,
                _ => move_it(&mut hz.motion),
            }
        }
        Item::Pad(i) => {
            let p = &mut map.bounce_pads[i];
            match id {
                Id::Width => p.half.x = v / 2.0,
                Id::Height => p.half.y = v / 2.0,
                Id::LaunchSpeed => {
                    p.launch = p.launch.normalize_or(vec2(0.0, -1.0)) * v;
                }
                Id::LaunchAngle => p.launch = towards(v, p.launch.length().max(4.0)),
                _ => {}
            }
        }
        Item::Spawn(_) => {}
        Item::Cannon(i) => {
            let c = &mut map.cannons[i];
            match id {
                Id::Swing => c.swing = v.to_radians(),
                Id::Power => c.power = v,
                Id::Period => c.period = v,
                Id::Phase => c.phase = v / 100.0,
                _ => {}
            }
        }
        Item::Beam(i) => {
            let b = &mut map.beams[i];
            match id {
                Id::Length => {
                    let half = (b.to - b.from).normalize_or(vec2(1.0, 0.0)) * (v / 2.0);
                    let mid = b.from.lerp(b.to, 0.5);
                    (b.from, b.to) = (mid - half, mid + half);
                }
                Id::Damage => b.damage = v,
                Id::Spin => b.spin = v,
                Id::Blinks => b.off = if on { 2.0 } else { 0.0 },
                Id::On => b.on = v,
                Id::Off => b.off = v,
                Id::Phase => b.phase = v / 100.0,
                _ => {}
            }
        }
        Item::Magnet(i) => {
            let m = &mut map.magnets[i];
            match id {
                Id::Radius => m.radius = v,
                Id::Pull => m.pull = v.copysign(m.pull),
                Id::Pushes => m.pull = if on { -m.pull.abs() } else { m.pull.abs() },
                Id::Flips => m.flip = if on { 5.0 } else { 0.0 },
                Id::FlipTime => m.flip = v,
                Id::Phase => m.phase = v / 100.0,
                _ => {}
            }
        }
        Item::Plate(i) => {
            let p = &mut map.plates[i];
            match id {
                Id::Width => p.half.x = v / 2.0,
                Id::Height => p.half.y = v / 2.0,
                Id::Hold => p.hold = v,
                Id::DoorTime => p.travel = v,
                _ => {}
            }
        }
        Item::Zone(i) => {
            let z = &mut map.zones[i];
            match (id, &mut z.kind) {
                (Id::Width, _) => z.half.x = v / 2.0,
                (Id::Height, _) => z.half.y = v / 2.0,
                (Id::ZoneKind, kind) => {
                    *kind = match choice {
                        0 => ZoneKind::Wind { push: vec2(0.0, -44.0), gust: 0.0 },
                        1 => ZoneKind::Gravity { scale: -1.0 },
                        _ => ZoneKind::Water,
                    }
                }
                (Id::WindSpeed, ZoneKind::Wind { push, .. }) => {
                    *push = push.normalize_or(vec2(0.0, -1.0)) * v.max(0.01);
                }
                (Id::WindAngle, ZoneKind::Wind { push, .. }) => {
                    *push = towards(v, push.length());
                }
                (Id::Gusts, ZoneKind::Wind { gust, .. }) => *gust = if on { 5.0 } else { 0.0 },
                (Id::GustTime, ZoneKind::Wind { gust, .. }) => *gust = v,
                (Id::Gravity, ZoneKind::Gravity { scale }) => *scale = v / 100.0,
                _ => {}
            }
        }
        Item::End(i, _) if id == Id::Opening => map.portals[i].half = v / 2.0,
        Item::End(..) => {}
        Item::Joint(i) => {
            let (a, b) = model::anchors(map, i);
            let j = &mut map.joints[i];
            match (id, &mut j.kind) {
                (Id::Collide, _) => j.collide = on,
                (Id::JointKind, kind) => {
                    *kind = match choice {
                        0 => JointKind::Hinge { limits: None, motor: None },
                        1 => JointKind::Rope { length: a.distance(b).max(0.1) },
                        _ => JointKind::Weld,
                    };
                    // Neither works at a distance.
                    if choice != 1 && a.distance(b) > 0.4 {
                        let j = map.joints[i];
                        if j.a == BodyRef::World {
                            map.joints[i].anchor_a = b;
                        } else {
                            map.joints[i].anchor_b = model::to_local(map, j.b, a);
                        }
                    }
                }
                (Id::RopeLength, JointKind::Rope { length }) => *length = v.max(a.distance(b)),
                (Id::Limited, JointKind::Hinge { limits, .. }) => {
                    *limits = on.then_some((-0.4, 0.4));
                }
                (Id::LimitLow, JointKind::Hinge { limits: Some((lo, hi)), .. }) => {
                    *lo = v.to_radians().min(*hi);
                }
                (Id::LimitHigh, JointKind::Hinge { limits: Some((lo, hi)), .. }) => {
                    *hi = v.to_radians().max(*lo);
                }
                (Id::Motor, JointKind::Hinge { motor, .. }) => {
                    *motor = on.then_some(MotorDef { speed: 1.2, max_torque: 900.0 });
                }
                (Id::MotorSpeed, JointKind::Hinge { motor: Some(m), .. }) => m.speed = v,
                (Id::Torque, JointKind::Hinge { motor: Some(m), .. }) => m.max_torque = v,
                _ => {}
            }
        }
    }
}

/// What the selection is, for the title of the panel.
pub fn title(map: &MapDef, sel: &Selection) -> String {
    let mut items = sel.iter().filter(|i| model::exists(map, **i)).copied();
    let Some(first) = items.next() else { return "Map".into() };
    if let Item::End(i, _) = first
        && sel.iter().all(|s| matches!(s, Item::End(k, _) if *k == i))
    {
        return format!("Portal {}", i + 1);
    }
    if sel.len() > 1 {
        return format!("{} things", sel.len());
    }
    match first {
        Item::Static(i) => {
            let s = &map.statics[i];
            let name = match s {
                _ if model::door_of(map, i).is_some() => "Door",
                StaticDef { brick: Some(_), .. } => "Breakable block",
                StaticDef { crumble: Some(_), .. } => "Crumbling platform",
                StaticDef { motion: Some(m), .. } if m.period > 0.0 => "Moving platform",
                StaticDef { belt, .. } if *belt != 0.0 => "Conveyor belt",
                StaticDef { one_way: true, .. } => "Ledge",
                StaticDef { surface: Surface::Rubber, .. } => "Bumper",
                _ => "Platform",
            };
            format!("{name} {}", i + 1)
        }
        Item::Prop(i) => {
            let p = &map.props[i];
            let name = match (p.kind, p.material) {
                (PropKind::Crate, _) => "Crate",
                (PropKind::Barrel, _) => "Barrel",
                (PropKind::ExplosiveBarrel, _) => "Explosive barrel",
                (PropKind::Plank, Material::Glass) => "Glass pane",
                (PropKind::Plank, _) => "Plank",
                (PropKind::Boulder, Material::Rubber) => "Beach ball",
                (PropKind::Boulder, _) => "Boulder",
                (PropKind::Spinner, _) => "Blade",
                (PropKind::ChainLink, _) => "Chain link",
            };
            format!("{name} {}", i + 1)
        }
        Item::Joint(i) => {
            let name = match map.joints[i].kind {
                JointKind::Hinge { .. } => "Pin",
                JointKind::Rope { .. } => "Rope",
                JointKind::Weld => "Glue",
            };
            format!("{name} {}", i + 1)
        }
        Item::Pad(i) => format!("Bounce pad {}", i + 1),
        Item::Hazard(i) => {
            let name = match map.hazards[i].kind {
                HazardKind::Lava => "Lava",
                HazardKind::Saw => "Saw",
                HazardKind::Spikes => "Spikes",
            };
            format!("{name} {}", i + 1)
        }
        Item::Spawn(i) => format!("Spawn point {}", i + 1),
        Item::Zone(i) => {
            let name = match map.zones[i].kind {
                ZoneKind::Wind { .. } => "Wind",
                ZoneKind::Gravity { .. } => "Gravity",
                ZoneKind::Water => "Water",
            };
            format!("{name} {}", i + 1)
        }
        Item::End(i, _) => format!("Portal {}", i + 1),
        Item::Cannon(i) => format!("Cannon {}", i + 1),
        Item::Beam(i) => format!("Laser {}", i + 1),
        Item::Magnet(i) => format!("Magnet {}", i + 1),
        Item::Plate(i) => format!("Button {}", i + 1),
    }
}
