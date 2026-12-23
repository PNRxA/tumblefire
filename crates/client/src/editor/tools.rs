//! The editor without its looks: what clicks, drags and commands do to the map.

use super::doc::{Doc, Topic};
use super::fields::{self, Id, Value};
use super::model::{self, Item, MIN_SIZE, Selection};
use super::palette::{self, Make};
use std::rc::Rc;
use tumblefire_core::Vec2;
use tumblefire_core::maps::limits;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Make(Make),
    Link(Link),
}

/// Joints, which are made by pointing at props, and wires between buttons and platforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Pin,
    Rope,
    Glue,
    Wire,
}

impl Link {
    pub const JOINTS: [Link; 3] = [Link::Pin, Link::Rope, Link::Glue];

    /// The name of its sign.
    pub fn sign(self) -> &'static str {
        match self {
            Link::Pin => "pin",
            Link::Rope => "rope",
            Link::Glue => "glue",
            Link::Wire => "wire",
        }
    }

    pub fn info(self) -> palette::Info {
        let (name, blurb) = match self {
            Link::Pin => ("Pin", "Click a thing to nail it to the sky, or to what lies under it."),
            Link::Rope => ("Rope", "Drag from a thing to another one, or to anywhere."),
            Link::Glue => ("Glue", "Click where two things overlap."),
            Link::Wire => {
                ("Wire", "Drag from a button to a platform that it should move, or let go.")
            }
        };
        palette::Info { name, blurb, drawn_out: false, stands: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// Something to drag on what is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// Side or corner of the box around it: -1, 0 or 1 in either direction.
    Size(i8, i8),
    /// Corner of a shape.
    Corner(usize),
    /// Middle of an edge of a shape, to be made a new corner.
    Edge(usize),
    Turn,
    /// Where a platform travels to, by itself or when its button is pressed.
    Travel,
    /// The same for one of the platforms of a button.
    Door(usize),
    /// Direction and strength of a bounce pad or wind.
    Aim,
    /// An end of a joint.
    Anchor(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub handle: Handle,
    pub at: Vec2,
}

/// Metres on the map per unit of launch speed and of wind, for arrows.
const LAUNCH_ARROW: f32 = 0.16;
const WIND_ARROW: f32 = 0.06;
/// Movement of the mouse, in reaches, that turns a click into a drag.
const DRAG: f32 = 0.5;

enum Gesture {
    None,
    /// Pressed on something.
    Press {
        item: Item,
        was_selected: bool,
    },
    Move {
        base: Rc<MapDef>,
        items: Selection,
    },
    Marquee {
        keep: Selection,
    },
    Grip {
        handle: Handle,
        item: Option<Item>,
        base: Rc<MapDef>,
        items: Selection,
    },
    Draw {
        make: Make,
        base: Rc<MapDef>,
    },
    Rope,
}

pub struct Editor {
    pub doc: Doc,
    pub tool: Tool,
    pub snap: bool,
    /// Grid size, m.
    pub step: f32,
    /// Changes happen on both sides.
    pub mirror: bool,
    pub clipboard: Option<MapDef>,
    gesture: Gesture,
    /// Where the button went down, and where the mouse is.
    start: Vec2,
    pub pointer: Vec2,
    pub hover: Option<Item>,
    /// Corners so far of a shape being clicked together.
    pub corners: Vec<Vec2>,
    /// Something to tell the player.
    pub say: Option<String>,
    mods: Mods,
}

impl Editor {
    pub fn new(map: MapDef) -> Self {
        Self {
            doc: Doc::new(map),
            tool: Tool::Select,
            snap: true,
            step: 0.5,
            mirror: false,
            clipboard: None,
            gesture: Gesture::None,
            start: Vec2::ZERO,
            pointer: Vec2::ZERO,
            hover: None,
            corners: vec![],
            say: None,
            mods: Mods::default(),
        }
    }

    pub fn map(&self) -> &MapDef {
        self.doc.map()
    }
    pub fn busy(&self) -> bool {
        !matches!(self.gesture, Gesture::None)
    }
    /// The rectangle that is being drawn to select things.
    pub fn marquee(&self) -> Option<(Vec2, Vec2)> {
        matches!(self.gesture, Gesture::Marquee { .. }).then_some((self.start, self.pointer))
    }
    /// The rope that is being drawn.
    pub fn rope(&self) -> Option<(Vec2, Vec2)> {
        matches!(self.gesture, Gesture::Rope).then_some((self.start, self.pointer))
    }

    pub fn take_tool(&mut self, tool: Tool) {
        self.cancel();
        self.tool = tool;
        if tool != Tool::Select {
            self.doc.select(Selection::new());
        }
    }

    /// Stops whatever is going on. False if there was nothing to stop.
    pub fn cancel(&mut self) -> bool {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::None);
        match gesture {
            Gesture::None if !self.corners.is_empty() => {
                self.corners.clear();
                return true;
            }
            Gesture::None => return false,
            _ => self.doc.cancel(),
        }
        true
    }
    /// What Escape does; false if there was nothing left to get out of.
    pub fn escape(&mut self) -> bool {
        if self.cancel() {
            return true;
        }
        if self.tool != Tool::Select {
            self.tool = Tool::Select;
            return true;
        }
        let any = !self.doc.sel.is_empty();
        self.doc.select(Selection::new());
        any
    }

    // ------------------------------------------------------------ the grid

    /// Snapping is off while Alt is held, or on if it is off otherwise.
    fn snapping(&self) -> bool {
        self.snap != self.mods.alt
    }
    fn round(&self, v: f32) -> f32 {
        if self.snapping() { (v / self.step).round() * self.step } else { v }
    }
    pub fn snapped(&self, p: Vec2) -> Vec2 {
        vec2(self.round(p.x), self.round(p.y))
    }
    /// By how much to shift something between `lo` and `hi` so that one of its edges, whichever
    /// is closer, lies on the grid, or its middle on that of the map.
    fn align(&self, lo: Vec2, hi: Vec2) -> Vec2 {
        if !self.snapping() {
            return Vec2::ZERO;
        }
        let edge = |lo: f32, hi: f32| {
            let (a, b) = (self.round(lo) - lo, self.round(hi) - hi);
            if a.abs() <= b.abs() + 1e-3 { a } else { b }
        };
        let mid = (lo.x + hi.x) / 2.0;
        let x = if mid.abs() < self.step * 0.4 { -mid } else { edge(lo.x, hi.x) };
        vec2(x, edge(lo.y, hi.y))
    }

    /// Where a new part ends up: on the grid, or on the floor below.
    fn settle_new(&self, map: &MapDef, part: &mut MapDef, stands: bool) {
        let items: Selection = model::all(part).into_iter().collect();
        // Ropes reach far up, and are of no interest here.
        let solid = items.iter().filter(|i| !matches!(i, Item::Joint(_)));
        let Some((lo, hi)) = model::bounds_of(part, solid) else { return };
        let mut by = self.align(lo, hi);
        if let Some(b) = part.beams.first() {
            by = self.snapped(b.from) - b.from;
        }
        if !part.spawns.is_empty() {
            by.x = self.round(part.spawns[0].x) - part.spawns[0].x;
        }
        model::shift(part, vec2(by.x, 0.0));
        let floor = (stands && self.snapping())
            .then(|| palette::rest_on_floor(map, part, &Selection::new()))
            .flatten();
        model::shift(part, vec2(0.0, floor.unwrap_or(by.y)));
    }

    // ------------------------------------------------------------ the mouse

    /// What would be placed by a click right now.
    pub fn ghost(&self) -> Option<MapDef> {
        match (self.tool, &self.gesture) {
            (Tool::Make(make), Gesture::None) if make != Make::Polygon => {
                Some(self.draft(make, self.map(), self.pointer, self.pointer))
            }
            _ => None,
        }
    }

    fn draft(&self, make: Make, map: &MapDef, from: Vec2, to: Vec2) -> MapDef {
        let dragged = from.distance(to) > 0.3 && make.info().drawn_out;
        if dragged {
            let mut part = make.draft(map, self.snapped(from), self.snapped(to), true);
            if make == Make::Seesaw || make == Make::Crate {
                self.settle_new(map, &mut part, make == Make::Crate);
            }
            part
        } else {
            let mut part = make.draft(map, to, to, false);
            self.settle_new(map, &mut part, make.info().stands);
            // Ropes are attached to what is above where the thing is in the end.
            if matches!(make, Make::Swing | Make::WreckingBall)
                && let Some(at) = part.props.first().map(|p| p.pos)
            {
                part = make.draft(map, at, at, false);
            }
            part
        }
    }

    /// `reach`: how far one may be off, m. That depends on the zoom.
    pub fn press(&mut self, at: Vec2, reach: f32, mods: Mods, double: bool) {
        self.finish_gesture();
        (self.start, self.pointer, self.mods) = (at, at, mods);
        self.doc.pause();
        match self.tool {
            Tool::Make(Make::Polygon) => return self.add_corner(at, reach, double),
            Tool::Make(make) => {
                let base = Rc::new(self.map().clone());
                self.gesture = Gesture::Draw { make, base };
                return self.drag(at, reach, mods);
            }
            Tool::Link(Link::Rope | Link::Wire) => {
                self.gesture = Gesture::Rope;
                return;
            }
            Tool::Link(link) => return self.nail(link, at),
            Tool::Select => {}
        }
        if let Some(grip) = self.grip_at(at, reach) {
            if double && self.edit_corner(grip) {
                return;
            }
            let item = self.lone();
            let base = Rc::new(self.map().clone());
            let items = self.doc.sel.clone();
            self.gesture = Gesture::Grip { handle: grip.handle, item, base, items };
            return;
        }
        let hits = model::hit(self.map(), at, reach);
        let chosen = hits.iter().copied().find(|i| self.doc.sel.contains(i));
        // Alt takes a part out of a contraption, and a double click what lies underneath.
        let pick = match chosen {
            Some(c) if double && hits.len() > 1 && !mods.alt => {
                let i = hits.iter().position(|h| *h == c).unwrap_or(0);
                Some(hits[(i + 1) % hits.len()])
            }
            Some(_) if mods.alt => hits.first().copied(),
            // What is selected can be dragged by any part of it, unless something small lies
            // on top, which would otherwise be hard to get at.
            other => other.or(hits.first().copied()),
        };
        let Some(item) = pick else {
            let keep = if mods.shift { self.doc.sel.clone() } else { Selection::new() };
            self.doc.select(keep.clone());
            self.gesture = Gesture::Marquee { keep };
            return;
        };
        let was_selected = self.doc.sel.contains(&item);
        let group = if mods.alt { [item].into() } else { model::whole(self.map(), item) };
        if !was_selected || mods.alt || double {
            let mut sel = if mods.shift { self.doc.sel.clone() } else { Selection::new() };
            sel.extend(group);
            self.doc.select(sel);
        }
        self.gesture = Gesture::Press { item, was_selected };
    }

    pub fn drag(&mut self, at: Vec2, reach: f32, mods: Mods) {
        (self.pointer, self.mods) = (at, mods);
        let by = at - self.start;
        match std::mem::replace(&mut self.gesture, Gesture::None) {
            Gesture::None => {
                self.hover = match self.tool {
                    Tool::Make(_) => None,
                    _ => model::hit(self.map(), at, reach).first().copied(),
                };
            }
            Gesture::Press { item, was_selected } => {
                if by.length() < reach * DRAG {
                    self.gesture = Gesture::Press { item, was_selected };
                    return;
                }
                let mut base = self.map().clone();
                let mut items = self.doc.sel.clone();
                if mods.ctrl {
                    // Leaves the original where it is.
                    let part = model::extract(&base, &items);
                    items = model::add(&mut base, &part, self.mirror);
                    if !self.fits(&base) {
                        return;
                    }
                    self.doc.preview(base.clone());
                    self.doc.sel = items.clone();
                }
                self.gesture = Gesture::Move { base: Rc::new(base), items };
                self.drag(at, reach, mods);
            }
            Gesture::Move { base, items } => {
                self.doc.preview(self.moved(&base, &items, by));
                self.gesture = Gesture::Move { base, items };
            }
            Gesture::Marquee { keep } => {
                let mut sel = model::inside(self.map(), self.start, at);
                sel.extend(keep.iter().copied());
                self.doc.select(sel);
                self.gesture = Gesture::Marquee { keep };
            }
            Gesture::Grip { handle, item, base, items } => {
                if let Some(map) = self.pulled(&base, handle, item, &items) {
                    self.doc.preview(map);
                }
                self.gesture = Gesture::Grip { handle, item, base, items };
            }
            Gesture::Draw { make, base } => {
                let part = self.draft(make, &base, self.start, at);
                let mut map = (*base).clone();
                let sel = model::add(&mut map, &part, self.mirror);
                if !self.fits(&map) {
                    return;
                }
                self.doc.preview(map);
                self.doc.sel = sel;
                self.gesture = Gesture::Draw { make, base };
            }
            Gesture::Rope => self.gesture = Gesture::Rope,
        }
    }

    pub fn release(&mut self, at: Vec2, reach: f32, mods: Mods) {
        self.drag(at, reach, mods);
        match std::mem::replace(&mut self.gesture, Gesture::None) {
            Gesture::Press { item, was_selected } if was_selected && !mods.alt => {
                let group = model::whole(self.map(), item);
                let mut sel = self.doc.sel.clone();
                if mods.shift {
                    sel.retain(|i| !group.contains(i));
                } else {
                    sel = group;
                }
                self.doc.select(sel);
            }
            Gesture::Draw { .. } => {
                self.doc.finish();
                // Shift: more of these.
                if !mods.shift {
                    self.tool = Tool::Select;
                }
            }
            Gesture::Rope if self.tool == Tool::Link(Link::Wire) => self.wire(self.start, at),
            Gesture::Rope => self.tie(self.start, at),
            _ => self.doc.finish(),
        }
    }

    /// Lets go of whatever is being dragged, where it is.
    pub fn finish_gesture(&mut self) {
        self.gesture = Gesture::None;
        self.doc.finish();
    }

    /// Whether the map may become this one. If not, the player is told.
    fn fits(&mut self, map: &MapDef) -> bool {
        self.say = model::no_room(self.map(), map).or(self.say.take());
        model::no_room(self.map(), map).is_none()
    }

    fn moved(&self, base: &MapDef, items: &Selection, by: Vec2) -> MapDef {
        let grabbed = self.start.x;
        model::edit(base, items, self.mirror, grabbed, |map, items| {
            let solid: Selection =
                items.iter().copied().filter(|i| !matches!(i, Item::Joint(_))).collect();
            let of = if solid.is_empty() { items } else { &solid };
            let Some((lo, hi)) = model::bounds_of(map, of) else { return };
            let mut by = by;
            let mut shift = self.align(lo + by, hi + by);
            // Going straight is easy with Shift.
            if self.mods.shift {
                if by.x.abs() > by.y.abs() {
                    (by.y, shift.y) = (0.0, 0.0);
                } else {
                    (by.x, shift.x) = (0.0, 0.0);
                }
            }
            // Lasers are thin, and it is their ends that count.
            if let [Item::Beam(i)] = items.iter().copied().collect::<Vec<_>>()[..] {
                let to = map.beams[i].from + by;
                shift = self.snapped(to) - to;
            }
            if let [Item::Spawn(i)] = items.iter().copied().collect::<Vec<_>>()[..] {
                let x = map.spawns[i].x + by.x;
                shift.x = self.round(x) - x;
            }
            by += shift;
            // Things that stand on the floor should do so afterwards.
            let loose = |i: &Item| match *i {
                Item::Prop(p) => !base.joints.iter().any(|j| model::holds(j).any(|h| h == p)),
                Item::Spawn(_) | Item::Pad(_) | Item::Plate(_) => true,
                _ => false,
            };
            if self.snapping() && items.iter().all(loose) && !self.mods.shift {
                let mut part = model::extract(map, items);
                model::shift(&mut part, by);
                if let Some(y) = palette::rest_on_floor(map, &part, items) {
                    by.y += y;
                }
            }
            model::translate(map, items, by);
        })
    }

    // ------------------------------------------------------------ handles

    /// The one item that is selected.
    fn lone(&self) -> Option<Item> {
        match self.doc.sel.len() {
            1 => self.doc.sel.first().copied(),
            _ => None,
        }
    }

    /// Handles of the selection; `reach` keeps them apart when zoomed out.
    pub fn grips(&self, reach: f32) -> Vec<Grip> {
        let mut out = vec![];
        if self.tool != Tool::Select {
            return out;
        }
        let map = self.map();
        let mut add = |handle, at| out.push(Grip { handle, at });
        let Some(item) = self.lone() else {
            if self.doc.sel.len() > 1
                && let Some((lo, hi)) = model::bounds_of(map, &self.doc.sel)
                && self.doc.sel.iter().any(|i| !matches!(i, Item::Spawn(_) | Item::Zone(_)))
            {
                add(Handle::Turn, vec2((lo.x + hi.x) / 2.0, lo.y - reach * 2.6));
            }
            return out;
        };
        let (pos, rot) = model::pose(map, item);
        let world = |local: Vec2| pos + local.rotated(rot);
        let motion = match item {
            Item::Static(i) => map.statics[i].motion,
            Item::Hazard(i) => map.hazards[i].motion,
            _ => None,
        };
        if let Some(m) = motion.filter(|m| m.period > 0.0) {
            add(Handle::Travel, pos + m.offset);
        }
        if let Item::Static(i) = item
            && let Some((p, d)) = model::door_of(map, i)
        {
            add(Handle::Travel, pos + map.plates[p].doors[d].offset);
        }
        match item {
            Item::Beam(i) => {
                add(Handle::Anchor(0), map.beams[i].from);
                add(Handle::Anchor(1), map.beams[i].to);
                return out;
            }
            Item::Cannon(i) => {
                let c = &map.cannons[i];
                add(Handle::Aim, pos + Vec2::from_angle(c.facing) * (c.power * LAUNCH_ARROW));
                return out;
            }
            Item::Magnet(i) => {
                for (x, y) in [(1i8, 0i8), (-1, 0), (0, 1), (0, -1)] {
                    let at = pos + vec2(x as f32, y as f32) * map.magnets[i].radius;
                    add(Handle::Size(x, y), at);
                }
                return out;
            }
            Item::Plate(i) => {
                for (d, door) in map.plates[i].doors.iter().enumerate() {
                    if let Some(s) = map.statics.get(door.piece as usize) {
                        add(Handle::Door(d), s.pos + door.offset);
                    }
                }
            }
            Item::Joint(i) => {
                let (a, b) = model::anchors(map, i);
                add(Handle::Anchor(0), a);
                if a.distance(b) > 0.3 {
                    add(Handle::Anchor(1), b);
                }
                return out;
            }
            Item::Spawn(_) => return out,
            Item::End(i, _) => {
                add(Handle::Turn, world(vec2(1.0 + reach, 0.0)));
                add(Handle::Size(0, -1), world(vec2(0.0, -map.portals[i].half)));
                add(Handle::Size(0, 1), world(vec2(0.0, map.portals[i].half)));
                return out;
            }
            Item::Pad(i) => add(Handle::Aim, pos + map.bounce_pads[i].launch * LAUNCH_ARROW),
            Item::Zone(i) => {
                if let ZoneKind::Wind { push, .. } = map.zones[i].kind {
                    add(Handle::Aim, pos + push * WIND_ARROW);
                }
            }
            _ => {}
        }
        let (lo, hi) = match model::shape(map, item) {
            Some(s) => model::bounds(&model::shape_points(s)),
            None => {
                let half = model::half_size(map, item);
                (half * -1.0, half)
            }
        };
        if !matches!(item, Item::Zone(_)) {
            let round = matches!(model::shape(map, item), Some(Shape::Ball { .. }));
            if !round {
                add(Handle::Turn, world(vec2((lo.x + hi.x) / 2.0, lo.y - reach * 2.6)));
            }
        }
        match model::shape(map, item) {
            Some(Shape::Poly { points }) => {
                for (i, p) in points.iter().enumerate() {
                    add(Handle::Corner(i), world(*p));
                }
                if points.len() < limits::POLY_POINTS {
                    for (i, p) in points.iter().enumerate() {
                        let next = points[(i + 1) % points.len()];
                        if p.distance(next) > reach * 4.0 {
                            add(Handle::Edge(i), world(p.lerp(next, 0.5)));
                        }
                    }
                }
            }
            Some(Shape::Ball { radius }) => {
                for (x, y) in [(1i8, 0i8), (-1, 0), (0, 1), (0, -1)] {
                    let at = pos + vec2(x as f32, y as f32) * *radius;
                    add(Handle::Size(x, y), at);
                }
            }
            _ => {
                let mid = lo.lerp(hi, 0.5);
                let half = (hi - lo) * 0.5;
                // Thin things need room to be grabbed themselves.
                let (wide, tall) = (half.x > reach * 1.6, half.y > reach * 1.6);
                let roomy = half.x > reach * 0.8 && half.y > reach * 0.8;
                let tiny = !wide && !tall && !roomy;
                for (x, y) in [(-1, -1), (1, -1), (1, 1), (-1, 1), (-1, 0), (1, 0), (0, -1), (0, 1)]
                {
                    let fits = match (x, y) {
                        (_, 0) if roomy => half.y > reach * 2.2,
                        (0, _) if roomy => half.x > reach * 2.2,
                        (_, 0) => wide || (tiny && half.x >= half.y),
                        (0, _) => tall || (tiny && half.y > half.x),
                        _ => roomy,
                    };
                    if fits {
                        let at = mid + vec2(half.x * x as f32, half.y * y as f32);
                        add(Handle::Size(x, y), world(at));
                    }
                }
            }
        }
        out
    }

    pub fn grip_at(&self, at: Vec2, reach: f32) -> Option<Grip> {
        let near = |g: &Grip| g.at.distance(at) < reach;
        let grips = self.grips(reach).into_iter().filter(near);
        grips.min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))
    }

    /// The map after a handle has been dragged to the pointer. `None` if that cannot be.
    fn pulled(
        &self,
        base: &MapDef,
        handle: Handle,
        item: Option<Item>,
        items: &Selection,
    ) -> Option<MapDef> {
        let p = self.pointer;
        let Some(item) = item else {
            // Turning a group.
            let (lo, hi) = model::bounds_of(base, items)?;
            let mid = lo.lerp(hi, 0.5);
            let by = self.turn(model::wrap((p - mid).angle() + std::f32::consts::FRAC_PI_2));
            return Some(model::edit(base, items, self.mirror, mid.x, |map, items| {
                model::rotate(map, items, mid, by);
            }));
        };
        let (pos, rot) = model::pose(base, item);
        // What is its own mirror image grows to both sides.
        let own = self.mirror
            && pos.x.abs() < 0.1
            && model::twin(base, &model::mirrored(base), item) == Some(item);
        let both = self.mods.shift || own;
        let mut fine = true;
        let map = model::edit(base, items, self.mirror, pos.x, |map, _| match handle {
            Handle::Size(x, y) => {
                self.size(map, item, x, y, both);
            }
            Handle::Turn => {
                let quarter = if matches!(item, Item::End(..)) { 0.0 } else { 1.0 };
                let angle = (p - pos).angle() + std::f32::consts::FRAC_PI_2 * quarter;
                let to = self.turn(model::wrap(angle));
                model::rotate(map, items, pos, to - rot);
            }
            Handle::Corner(i) | Handle::Edge(i) => {
                fine = self.reshape(map, item, handle, i).is_some();
            }
            Handle::Travel | Handle::Door(_)
                if matches!(handle, Handle::Door(_))
                    || matches!(item, Item::Static(i) if model::door_of(map, i).is_some()) =>
            {
                let door = match (handle, item) {
                    (Handle::Door(d), Item::Plate(p)) => Some((p, d)),
                    (_, Item::Static(i)) => model::door_of(map, i),
                    _ => None,
                };
                let Some((p, d)) = door else { return };
                let from = map.statics[map.plates[p].doors[d].piece as usize].pos;
                let grid = self.straight(self.snapped(self.pointer - from));
                map.plates[p].doors[d].offset = grid;
            }
            Handle::Door(_) => {}
            Handle::Travel => {
                let motion = match item {
                    Item::Static(i) => &mut map.statics[i].motion,
                    Item::Hazard(i) => &mut map.hazards[i].motion,
                    _ => return,
                };
                if let Some(m) = motion {
                    m.offset = self.straight(self.snapped(p - pos));
                }
            }
            Handle::Aim => {
                let to = p - pos;
                let angle = self.turn(to.angle());
                let aim = |per: f32, step: f32, lo: f32, hi: f32| {
                    let mut size = to.length() / per;
                    if self.snapping() {
                        size = (size / step).round() * step;
                    }
                    Vec2::from_angle(angle) * size.clamp(lo, hi)
                };
                match item {
                    Item::Cannon(i) => {
                        let (lo, hi) = (limits::CANNON_POWER.start(), limits::CANNON_POWER.end());
                        let c = &mut map.cannons[i];
                        (c.power, c.facing) = (aim(LAUNCH_ARROW, 1.0, *lo, *hi).length(), angle);
                    }
                    Item::Pad(i) => map.bounce_pads[i].launch = aim(LAUNCH_ARROW, 1.0, 4.0, 40.0),
                    Item::Zone(i) => {
                        if let ZoneKind::Wind { push, .. } = &mut map.zones[i].kind {
                            *push = aim(WIND_ARROW, 2.0, 2.0, limits::WIND);
                        }
                    }
                    _ => {}
                }
            }
            Handle::Anchor(end) => match item {
                Item::Joint(i) => self.reattach(map, i, end),
                Item::Beam(i) => {
                    let to = self.snapped(self.pointer);
                    let b = &mut map.beams[i];
                    let (held, pulled) =
                        if end == 0 { (b.to, &mut b.from) } else { (b.from, &mut b.to) };
                    if limits::BEAM_LENGTH.contains(&held.distance(to)) {
                        *pulled = to;
                    }
                }
                _ => {}
            },
        });
        fine.then_some(map)
    }

    /// Only sideways or only up and down while Shift is held.
    fn straight(&self, by: Vec2) -> Vec2 {
        match (self.mods.shift, by.x.abs() > by.y.abs()) {
            (false, _) => by,
            (_, true) => vec2(by.x, 0.0),
            (_, false) => vec2(0.0, by.y),
        }
    }

    /// Angles snap to steps of 15 degrees.
    fn turn(&self, angle: f32) -> f32 {
        const STEP: f32 = std::f32::consts::PI / 12.0;
        if self.snapping() { (angle / STEP).round() * STEP } else { angle }
    }

    fn size(&self, map: &mut MapDef, item: Item, x: i8, y: i8, both: bool) {
        let (pos, rot) = model::pose(map, item);
        // On the grid of the map if it is upright, else in steps of its own.
        let upright = (rot / std::f32::consts::FRAC_PI_2).fract().abs() < 1e-3;
        let local = if upright {
            (self.snapped(self.pointer) - pos).rotated(-rot)
        } else {
            (self.pointer - pos).rotated(-rot)
        };
        if let Item::End(i, _) = item {
            let half = local.y.abs();
            map.portals[i].half =
                half.clamp(*limits::PORTAL_HALF.start(), *limits::PORTAL_HALF.end());
            return;
        }
        let ball = matches!(model::shape(map, item), Some(Shape::Ball { .. }));
        if ball || matches!(item, Item::Magnet(_)) {
            let d = (self.pointer - pos).length();
            let r = if self.snapping() { (d * 10.0).round() / 10.0 } else { d };
            return fields::set(map, &[item].into(), Id::Radius, Value::Number(r.max(0.1)));
        }
        let half = model::half_size(map, item);
        let side = |v: f32, half: f32, s: i8| {
            let s = s as f32;
            if s == 0.0 {
                return (-half, half);
            }
            let to = (v * s).max(if both { MIN_SIZE / 2.0 } else { MIN_SIZE - half });
            let from = if both { -to } else { -half };
            if s > 0.0 { (from, to) } else { (-to, -from) }
        };
        let (l, r) = side(local.x, half.x, x);
        let (t, b) = side(local.y, half.y, y);
        let mid = vec2(l + r, t + b) * 0.5;
        let one = Selection::from([item]);
        if x != 0 {
            fields::set(map, &one, Id::Width, Value::Number(r - l));
        }
        if y != 0 {
            fields::set(map, &one, Id::Height, Value::Number(b - t));
        }
        // Only as far as its size could be changed.
        let now = model::half_size(map, item);
        let part = |mid: f32, old: f32, new: f32, want: f32| {
            if (want - old).abs() < 1e-4 { 0.0 } else { mid * (new - old) / (want - old) }
        };
        let mid = vec2(
            part(mid.x, half.x, now.x, (r - l) / 2.0),
            part(mid.y, half.y, now.y, (b - t) / 2.0),
        );
        model::translate(map, &one, mid.rotated(rot));
    }

    fn reshape(&self, map: &mut MapDef, item: Item, handle: Handle, i: usize) -> Option<()> {
        let (pos, rot) = model::pose(map, item);
        let shape = match item {
            Item::Static(k) => &mut map.statics[k].shape,
            Item::Prop(k) => &mut map.props[k].shape,
            Item::Hazard(k) => &mut map.hazards[k].shape,
            _ => return None,
        };
        let Shape::Poly { points } = shape else { return None };
        let to = (self.snapped(self.pointer) - pos).rotated(-rot);
        match handle {
            Handle::Edge(_) => points.insert(i + 1, to),
            _ => *points.get_mut(i)? = to,
        }
        if !model::is_convex(points) {
            return None;
        }
        // Props turn about their middle.
        let (lo, hi) = model::bounds(points);
        let mid = lo.lerp(hi, 0.5);
        points.iter_mut().for_each(|p| *p = *p - mid);
        model::translate(map, &[item].into(), mid.rotated(rot));
        Some(())
    }

    /// Double click on a corner removes it.
    fn edit_corner(&mut self, grip: Grip) -> bool {
        let (Handle::Corner(i), Some(item)) = (grip.handle, self.lone()) else { return false };
        let sel = self.doc.sel.clone();
        let mut fine = false;
        let map = model::edit(self.map(), &sel, self.mirror, grip.at.x, |map, _| {
            let shape = match item {
                Item::Static(k) => &mut map.statics[k].shape,
                Item::Prop(k) => &mut map.props[k].shape,
                Item::Hazard(k) => &mut map.hazards[k].shape,
                _ => return,
            };
            if let Shape::Poly { points } = shape
                && points.len() > 3
            {
                points.remove(i);
                fine = true;
            }
        });
        if fine {
            self.doc.change(None, map);
        }
        fine
    }

    /// Whether the selection is a box that can be turned into a shape with corners.
    pub fn can_cut(&self) -> bool {
        self.lone()
            .is_some_and(|item| matches!(model::shape(self.map(), item), Some(Shape::Box { .. })))
    }
    pub fn cut(&mut self) {
        let sel = self.doc.sel.clone();
        self.apply(None, &sel, |map, items| {
            for &item in items {
                let shape = match item {
                    Item::Static(k) => &mut map.statics[k].shape,
                    Item::Prop(k) => &mut map.props[k].shape,
                    Item::Hazard(k) => &mut map.hazards[k].shape,
                    _ => continue,
                };
                if let Shape::Box { .. } = shape {
                    *shape = Shape::Poly { points: model::shape_points(shape) };
                }
            }
        });
    }

    // ------------------------------------------------------------ shapes and joints

    fn add_corner(&mut self, at: Vec2, reach: f32, double: bool) {
        let p = self.snapped(at);
        let closes = self.corners.first().is_some_and(|c| c.distance(at) < reach);
        if closes && self.corners.len() > 2 || double {
            return self.finish_shape();
        }
        if self.corners.iter().all(|c| c.distance(p) > 0.1) {
            self.corners.push(p);
        }
        if self.corners.len() >= limits::POLY_POINTS {
            self.finish_shape();
        }
    }

    /// Makes a platform of the corners clicked so far.
    pub fn finish_shape(&mut self) {
        if self.corners.len() < 3 {
            return;
        }
        let points = model::hull(&std::mem::take(&mut self.corners));
        if !model::is_convex(&points) {
            self.say = Some("That is a line, not a shape".into());
            return;
        }
        let (shape, mid) = model::poly(&points);
        let mut part = MapDef::default();
        part.statics.push(StaticDef::new(shape, mid));
        self.insert(&part);
        if !self.mods.shift {
            self.tool = Tool::Select;
        }
    }

    /// Adds a part as one step and selects it.
    fn insert(&mut self, part: &MapDef) {
        let mut map = self.map().clone();
        let sel = model::add(&mut map, part, self.mirror);
        if self.fits(&map) {
            self.doc.change(None, map);
            self.doc.select(sel);
        }
    }

    /// Props at a point, the topmost first.
    fn props_at(&self, map: &MapDef, at: Vec2) -> Vec<u16> {
        let on = |i: &usize| model::contains(&model::outline(map, Item::Prop(*i)), at);
        (0..map.props.len()).rev().filter(on).map(|i| i as u16).collect()
    }

    /// Adds a joint, and its mirror image between the images of what it holds.
    fn add_joint(&mut self, joint: JointDef) {
        let base = self.map();
        let mut map = base.clone();
        map.joints.push(joint);
        if self.mirror {
            let flipped = model::mirrored(&map);
            let mut image = flipped.joints[flipped.joints.len() - 1];
            let find = |body: BodyRef| match body {
                BodyRef::World => Some(BodyRef::World),
                BodyRef::Prop(p) => match model::twin(&map, &flipped, Item::Prop(p as usize)) {
                    Some(Item::Prop(t)) => Some(BodyRef::Prop(t as u16)),
                    _ => None,
                },
            };
            if let (Some(a), Some(b)) = (find(joint.a), find(joint.b)) {
                (image.a, image.b) = (a, b);
                let (p, q) = {
                    let last = map.joints.len() - 1;
                    model::anchors(&map, last)
                };
                map.joints.push(image);
                let (r, s) = model::anchors(&map, map.joints.len() - 1);
                // One in the middle is its own image.
                let same = |a: Vec2, b: Vec2| a.distance(b) < 0.1;
                if (same(p, r) && same(q, s)) || (same(p, s) && same(q, r)) {
                    map.joints.pop();
                }
            }
        }
        let at = base.joints.len();
        if !self.fits(&map) {
            return;
        }
        self.doc.change(None, map);
        self.doc.select([Item::Joint(at)].into());
        if !self.mods.shift {
            self.tool = Tool::Select;
        }
    }

    fn nail(&mut self, link: Link, at: Vec2) {
        let map = self.map().clone();
        let props = self.props_at(&map, at);
        let Some(&top) = props.first() else {
            self.say = Some("Click on a crate, a plank or some other loose thing".into());
            return;
        };
        let under = props.get(1).map_or(BodyRef::World, |&p| BodyRef::Prop(p));
        if link == Link::Glue && under == BodyRef::World {
            self.say = Some("Glue needs two things that overlap here".into());
            return;
        }
        // Not quite in the middle is hardly ever meant.
        let (centre, _) = model::pose(&map, Item::Prop(top as usize));
        let at = if self.snapping() && centre.distance(at) < 0.35 { centre } else { at };
        let kind = match link {
            Link::Glue => JointKind::Weld,
            _ => JointKind::Hinge { limits: None, motor: None },
        };
        self.add_joint(JointDef {
            a: under,
            b: BodyRef::Prop(top),
            anchor_a: model::to_local(&map, under, at),
            anchor_b: model::to_local(&map, BodyRef::Prop(top), at),
            kind,
            collide: false,
        });
    }

    fn tie(&mut self, from: Vec2, to: Vec2) {
        let map = self.map().clone();
        let end = |p: Vec2| match self.props_at(&map, p).first() {
            Some(&i) => (BodyRef::Prop(i), p),
            None => (BodyRef::World, self.snapped(p)),
        };
        let (mut a, mut b) = (end(from), end(to));
        if b.0 == BodyRef::World {
            std::mem::swap(&mut a, &mut b);
        }
        let length = a.1.distance(b.1);
        if b.0 == BodyRef::World || a.0 == b.0 || length < 0.3 {
            let hint = "Drag from a loose thing to where the rope should end";
            self.say = Some(hint.into());
            return;
        }
        self.add_joint(JointDef {
            a: a.0,
            b: b.0,
            anchor_a: model::to_local(&map, a.0, a.1),
            anchor_b: model::to_local(&map, b.0, b.1),
            kind: JointKind::Rope { length },
            collide: a.0 != BodyRef::World,
        });
    }

    /// Connects a button with a platform, or takes the wire away if there is one.
    fn wire(&mut self, from: Vec2, to: Vec2) {
        let map = self.map().clone();
        let button = |at: Vec2| {
            let near = |i: &usize| map.plates[*i].pos.distance(at) < 0.7;
            (0..map.plates.len())
                .find(|&i| model::contains(&model::outline(&map, Item::Plate(i)), at) || near(&i))
        };
        let platform = |at: Vec2| {
            (0..map.statics.len())
                .rev()
                .find(|&i| model::contains(&model::outline(&map, Item::Static(i)), at))
        };
        let ends = button(from).zip(platform(to)).or_else(|| button(to).zip(platform(from)));
        let Some((plate, piece)) = ends else {
            self.say = Some("Drag from a button to a platform".into());
            return;
        };
        let s = &map.statics[piece];
        if s.motion.is_some() || s.crumble.is_some() || s.brick.is_some() {
            self.say =
                Some("A platform that moves, crumbles or breaks cannot have a button".into());
            return;
        }
        let connected = model::door_of(&map, piece).is_some_and(|(p, _)| p == plate);
        if !connected && map.plates[plate].doors.len() >= limits::DOORS {
            self.say = Some("That is enough for one button".into());
            return;
        }
        // Out of its own way: doors go up, floors to the side.
        let half = model::half_size(&map, Item::Static(piece));
        let offset = match half.y > half.x {
            true => vec2(0.0, -half.y * 2.0),
            false => vec2(half.x * 2.0 * if s.pos.x > 0.0 { -1.0 } else { 1.0 }, 0.0),
        };
        let mut changes = vec![(plate, piece, offset)];
        if self.mirror {
            let flipped = model::mirrored(&map);
            let twin = |item| model::twin(&map, &flipped, item);
            if let (Some(Item::Plate(p)), Some(Item::Static(s))) =
                (twin(Item::Plate(plate)), twin(Item::Static(piece)))
                && s != piece
            {
                changes.push((p, s, vec2(-offset.x, offset.y)));
            }
        }
        let mut map = map.clone();
        for (plate, piece, offset) in changes {
            // It obeys one button only.
            if let Some((p, d)) = model::door_of(&map, piece) {
                map.plates[p].doors.remove(d);
            }
            if !connected && map.plates[plate].doors.len() < limits::DOORS {
                map.plates[plate].doors.push(DoorDef { piece: piece as u16, offset });
            }
        }
        let items = Selection::from([Item::Static(piece)]);
        let map = model::edit(&map, &items, false, 0.0, |_, _| {});
        self.doc.change(None, map);
        self.doc.select(items);
        if !self.mods.shift {
            self.tool = Tool::Select;
        }
    }

    /// Moves an end of a joint to the pointer; both of them if it is a pin.
    fn reattach(&self, map: &mut MapDef, i: usize, end: usize) {
        let (a, b) = model::anchors(map, i);
        let j = map.joints[i];
        let to = |body| {
            let p = if body == BodyRef::World { self.snapped(self.pointer) } else { self.pointer };
            model::to_local(map, body, p)
        };
        match j.kind {
            JointKind::Rope { length } => {
                let slack = length - a.distance(b);
                if end == 0 {
                    map.joints[i].anchor_a = to(j.a);
                } else {
                    map.joints[i].anchor_b = to(j.b);
                }
                let (a, b) = model::anchors(map, i);
                let length = (a.distance(b) + slack).clamp(0.1, 60.0);
                map.joints[i].kind = JointKind::Rope { length };
            }
            _ => {
                let p = self.pointer;
                let (a, b) = (model::to_local(map, j.a, p), model::to_local(map, j.b, p));
                (map.joints[i].anchor_a, map.joints[i].anchor_b) = (a, b);
            }
        }
    }

    // ------------------------------------------------------------ commands

    /// Changes elements as one step, or as part of the previous one with the same topic.
    pub fn apply(
        &mut self,
        topic: Option<Topic>,
        items: &Selection,
        op: impl FnOnce(&mut MapDef, &Selection),
    ) {
        self.finish_gesture();
        let lead = self.doc.sel.iter().map(|&i| model::pose(self.map(), i).0.x).sum::<f32>();
        let map = model::edit(self.map(), items, self.mirror, lead, op);
        self.doc.change(topic, map);
    }

    pub fn set(&mut self, id: Id, value: Value) {
        let sel = self.doc.sel.clone();
        // A number that is being dragged is one step, one after the other are two: the document
        // is paused whenever a button goes down, see `Hand`.
        let topic = matches!(value, Value::Number(_)).then(|| topic(id));
        self.apply(topic, &sel, |map, items| fields::set(map, items, id, value));
    }

    /// Changes the map as a whole.
    pub fn set_map(&mut self, topic: Option<Topic>, change: impl FnOnce(&mut MapDef)) {
        self.finish_gesture();
        let mut map = self.map().clone();
        change(&mut map);
        self.doc.change(topic, map);
    }

    pub fn undo(&mut self) -> bool {
        self.cancel() || self.doc.undo()
    }
    pub fn redo(&mut self) -> bool {
        self.finish_gesture();
        self.doc.redo()
    }

    pub fn select_all(&mut self) {
        self.finish_gesture();
        self.tool = Tool::Select;
        self.doc.select(model::all(self.map()).into_iter().collect());
    }

    pub fn delete(&mut self) {
        self.finish_gesture();
        let mut map = self.map().clone();
        let sel =
            if self.mirror { model::with_twins(&map, &self.doc.sel) } else { self.doc.sel.clone() };
        model::remove(&mut map, &sel);
        self.doc.change(None, map);
        self.doc.select(Selection::new());
    }

    pub fn copy(&mut self) -> bool {
        let part = model::extract(self.map(), &self.doc.sel);
        if model::is_empty(&part) {
            return false;
        }
        self.clipboard = Some(part);
        true
    }
    pub fn cut_out(&mut self) {
        if self.copy() {
            self.delete();
        }
    }
    /// Pastes around the pointer, or a point nearby.
    pub fn paste(&mut self, at: Vec2) {
        let Some(mut part) = self.clipboard.clone() else { return };
        self.finish_gesture();
        self.tool = Tool::Select;
        let items = model::all(&part);
        let Some((lo, hi)) = model::bounds_of(&part, &items) else { return };
        model::shift(&mut part, at - lo.lerp(hi, 0.5));
        let (lo, hi) = model::bounds_of(&part, &items).unwrap_or((lo, hi));
        model::shift(&mut part, self.align(lo, hi));
        self.insert(&part);
    }
    pub fn duplicate(&mut self) {
        self.finish_gesture();
        let mut part = model::extract(self.map(), &self.doc.sel);
        if model::is_empty(&part) {
            return;
        }
        let d = self.step.max(0.5);
        model::shift(&mut part, vec2(d, -d));
        self.insert(&part);
    }

    pub fn nudge(&mut self, by: Vec2) {
        let sel = self.doc.sel.clone();
        self.apply(Some("nudge"), &sel, |map, items| model::translate(map, items, by));
    }

    pub fn turn_by(&mut self, by: f32) {
        let sel = self.doc.sel.clone();
        let Some((lo, hi)) = model::bounds_of(self.map(), &sel) else { return };
        let mid = match self.lone() {
            Some(item) => model::pose(self.map(), item).0,
            None => lo.lerp(hi, 0.5),
        };
        self.apply(Some("turn"), &sel, |map, items| model::rotate(map, items, mid, by));
    }

    /// Swaps left and right of the selection, where it is.
    pub fn flip(&mut self) {
        self.finish_gesture();
        let mut map = self.map().clone();
        let sel = &self.doc.sel;
        let Some((lo, hi)) = model::bounds_of(&map, sel) else { return };
        let twins = if self.mirror { model::with_twins(&map, sel) } else { Selection::new() };
        // The images turn around the image of that place.
        let sides = [(sel.clone(), lo.x + hi.x), (&twins - sel, -lo.x - hi.x)];
        for (items, axis) in sides.into_iter().filter(|s| !s.0.is_empty()) {
            let Some(items) = model::with_joints(&map, &items) else {
                self.say = Some("Select the whole contraption to flip it".into());
                return;
            };
            model::flip_over(&mut map, &items, axis);
        }
        self.doc.change(None, map);
    }

    /// Adds the mirror image of the selection on the other side.
    pub fn copy_across(&mut self) {
        self.finish_gesture();
        let part = model::extract(self.map(), &self.doc.sel);
        if model::is_empty(&part) || model::is_symmetric(&part) {
            self.say = Some("Select something on one side first".into());
            return;
        }
        // Not where there is one already.
        let flipped = model::mirrored(self.map());
        if self.doc.sel.iter().all(|&i| model::twin(self.map(), &flipped, i).is_some()) {
            self.say = Some("The other side has that already".into());
            return;
        }
        let mut map = self.map().clone();
        let sel = model::insert(&mut map, &model::mirrored(&part));
        if self.fits(&map) {
            self.doc.change(None, map);
            self.doc.select(sel);
        }
    }

    /// Makes one side of the map look like the other.
    pub fn symmetric(&mut self, left: bool) {
        self.finish_gesture();
        let map = model::make_symmetric(self.map(), left);
        if !self.fits(&map) {
            return;
        }
        self.doc.select(Selection::new());
        if !self.doc.change(None, map) {
            self.say = Some("Both sides are the same already".into());
        }
    }

    /// Adds spawn points until there are enough.
    /// Finds other places for spawn points that are not good.
    pub fn replace_spawns(&mut self, bad: &Selection) {
        self.finish_gesture();
        let mut map = self.map().clone();
        let before = map.spawns.len();
        let bad: Selection = bad.iter().copied().filter(|i| matches!(i, Item::Spawn(_))).collect();
        model::remove(&mut map, &bad);
        let lost = before - map.spawns.len();
        map.spawns.extend(palette::find_spawns(&map, lost, self.mirror));
        if map.spawns.len() < before {
            self.say = Some("There is not enough floor for all spawn points".into());
        }
        self.doc.change(None, map);
        self.doc.select(Selection::new());
    }
    pub fn fill_spawns(&mut self) {
        self.finish_gesture();
        let have = self.map().spawns.len();
        let want = limits::MIN_SPAWNS.saturating_sub(have);
        let more = if want == 0 { 2 } else { want }.min(limits::MAX_SPAWNS.saturating_sub(have));
        let new = palette::find_spawns(self.map(), more, self.mirror);
        if new.len() < more {
            self.say = Some("There is not enough floor for more spawn points".into());
        }
        if new.is_empty() {
            return;
        }
        let mut map = self.map().clone();
        let first = map.spawns.len();
        map.spawns.extend(new);
        let sel = (first..map.spawns.len()).map(Item::Spawn).collect();
        self.doc.change(None, map);
        self.doc.select(sel);
    }
}

fn topic(id: Id) -> Topic {
    match id {
        Id::X | Id::Y => "place",
        Id::Width | Id::Height | Id::Radius | Id::Opening => "size",
        Id::Angle => "angle",
        Id::Belt => "belt",
        Id::CrumbleDelay => "crumble delay",
        Id::CrumbleGone => "crumble gone",
        Id::TravelX | Id::TravelY => "travel",
        Id::Period => "period",
        Id::Phase => "phase",
        Id::Spin => "spin",
        Id::Density => "density",
        Id::Health => "health",
        Id::Damage => "damage",
        Id::Knockback => "knockback",
        Id::LaunchSpeed | Id::LaunchAngle => "launch",
        Id::WindSpeed | Id::WindAngle => "wind",
        Id::GustTime => "gust",
        Id::Gravity => "gravity",
        Id::RopeLength => "rope",
        Id::LimitLow | Id::LimitHigh => "limit",
        Id::MotorSpeed | Id::Torque => "motor",
        Id::Back => "back",
        Id::DoorX | Id::DoorY => "door",
        Id::Hold => "hold",
        Id::DoorTime => "door time",
        Id::Swing => "swing",
        Id::Power => "power",
        Id::Length => "length",
        Id::On => "on",
        Id::Off => "off",
        Id::Pull => "pull",
        Id::FlipTime => "flip",
        _ => "other",
    }
}
