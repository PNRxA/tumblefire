//! Maps as data. Sent in full, so clients can draw maps they have never seen.

use super::*;
use crate::DT;
use std::f32::consts::TAU;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapDef {
    pub name: String,
    pub theme: Theme,
    /// Half extents of the visible arena, centred on the origin (normally 16 x 9).
    pub half_size: Vec2,
    /// Blobs further than this beyond the arena edge are ringed out.
    pub kill_margin: f32,
    pub statics: Vec<StaticDef>,
    pub props: Vec<PropDef>,
    pub joints: Vec<JointDef>,
    pub bounce_pads: Vec<BouncePadDef>,
    pub hazards: Vec<HazardDef>,
    /// At least one; ideally [`crate::MAX_PLAYERS`].
    pub spawns: Vec<Vec2>,
    pub zones: Vec<ZoneDef>,
    pub portals: Vec<PortalDef>,
}

/// Palette/background hint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Dusk,
    Foundry,
    Glacier,
    Meadow,
    Neon,
    Desert,
    /// A harbour in the tropics, at sunset.
    Lagoon,
    /// A space station with a view.
    Orbit,
    /// Among the clouds, on a fine day.
    Cloudtop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Ball {
        radius: f32,
    },
    /// Half extents.
    Box {
        half: Vec2,
    },
    /// Convex, in order around the outline, relative to the owner's position.
    Poly {
        points: Vec<Vec2>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surface {
    #[default]
    Normal,
    /// Hardly any friction.
    Ice,
    /// Bouncy.
    Rubber,
}

/// Immovable (or scripted) geometry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StaticDef {
    pub shape: Shape,
    pub pos: Vec2,
    pub rot: f32,
    pub surface: Surface,
    /// Can be jumped through from below and dropped through with [`Buttons::DOWN`].
    pub one_way: bool,
    pub motion: Option<MotionDef>,
    /// Conveyor belt: speed of the surface, m/s, clockwise around the shape (so to the right along
    /// the top when positive). 0 = not a belt.
    pub belt: f32,
    /// Falls apart after being stood on or shot, and comes back later.
    pub crumble: Option<CrumbleDef>,
}

/// See [`StaticDef::crumble`]. What state such platforms are in comes in [`Snapshot::crumbles`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrumbleDef {
    /// Seconds from the first touch until it gives way.
    pub delay: f32,
    /// Seconds until it is back. It waits for blobs to get out of the way first.
    pub gone: f32,
}

/// Movement that is a pure function of time since [`MapInstance::started`], so it needs no
/// snapshot data: both sides evaluate [`MotionDef::pose`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionDef {
    /// Eases between the base position and base + `offset`.
    pub offset: Vec2,
    /// Seconds for a full back-and-forth.
    pub period: f32,
    /// Starting point within the cycle, 0..1.
    pub phase: f32,
    /// Continuous rotation, rad/s.
    pub spin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PropKind {
    Crate,
    Barrel,
    /// Explodes when destroyed.
    ExplosiveBarrel,
    Plank,
    /// Part of a chain or rope; usually indestructible.
    ChainLink,
    /// Rotating arm driven by a motorised hinge.
    Spinner,
    Boulder,
}

/// A dynamic rigid body. The shape's origin is the body position in [`PropState`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropDef {
    pub kind: PropKind,
    pub shape: Shape,
    pub pos: Vec2,
    pub rot: f32,
    /// kg per square metre. A default blob is about 1.
    pub density: f32,
    /// `None` = indestructible.
    pub hp: Option<f32>,
    pub material: Material,
}

/// What a prop is made of: decides friction, bounciness, brittleness and how it should look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Material {
    #[default]
    Wood,
    Metal,
    Stone,
    /// Shatters when it hits something hard.
    Glass,
    /// Hardly any friction.
    Ice,
    /// Bouncy.
    Rubber,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyRef {
    World,
    /// Index into [`MapDef::props`].
    Prop(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointDef {
    pub a: BodyRef,
    pub b: BodyRef,
    /// In the body's local space (world space for [`BodyRef::World`]).
    pub anchor_a: Vec2,
    pub anchor_b: Vec2,
    pub kind: JointKind,
    /// Whether the two bodies collide with each other.
    pub collide: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum JointKind {
    /// Pins the anchors together.
    Hinge { limits: Option<(f32, f32)>, motor: Option<MotorDef> },
    /// Keeps the anchors within `length`; draw it as a rope.
    Rope { length: f32 },
    /// Rigidly glued in the initial relative pose.
    Weld,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotorDef {
    /// rad/s
    pub speed: f32,
    pub max_torque: f32,
}

/// Box-shaped trigger that launches whatever touches it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BouncePadDef {
    pub pos: Vec2,
    pub half: Vec2,
    pub rot: f32,
    /// Launch velocity, world space.
    pub launch: Vec2,
}

/// Box in which physics is a little different, for blobs, bullets and loose props alike. Axis
/// aligned and immaterial; zones may overlap, in which case their effects add up.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoneDef {
    pub kind: ZoneKind,
    pub pos: Vec2,
    pub half: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ZoneKind {
    /// Pushes with a constant acceleration, m/s^2. For comparison: gravity is 28.
    Wind {
        push: Vec2,
        /// Seconds of a full cycle of blowing and calm, see [`ZoneDef::wind_at`]; 0 = always on.
        gust: f32,
    },
    /// Multiplies gravity. Below zero things fall up, and blobs walk and jump on the ceiling.
    Gravity { scale: f32 },
    /// Light things float, everything is slowed down, and blobs can swim: jump at any time. The
    /// upper edge is the surface.
    Water,
}

/// Two openings that lead into each other, keeping momentum. Whatever touches one from the front
/// comes out of the other.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PortalDef {
    pub ends: [PortalEnd; 2],
    /// Half the width of both openings, m.
    pub half: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PortalEnd {
    /// Middle of the opening. Put it flush with a wall or floor, or in mid-air: it can be passed
    /// from behind without anything happening.
    pub pos: Vec2,
    /// Direction it faces, i.e. in which things come out, radians.
    pub facing: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HazardKind {
    Lava,
    Saw,
    Spikes,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HazardDef {
    pub kind: HazardKind,
    pub shape: Shape,
    pub pos: Vec2,
    pub rot: f32,
    pub damage_per_second: f32,
    /// Speed (m/s) at which victims are thrown off.
    pub knockback: f32,
    pub motion: Option<MotionDef>,
}

impl MotionDef {
    /// Position and rotation of something based at `pos`/`rot`, `t` seconds after the map started.
    pub fn pose(&self, pos: Vec2, rot: f32, t: f32) -> (Vec2, f32) {
        let k = if self.period > 0.0 {
            0.5 - 0.5 * ((t / self.period + self.phase) * TAU).cos()
        } else {
            0.0
        };
        (pos + self.offset * k, rot + self.spin * t)
    }
}

impl MapInstance {
    /// Seconds on the map's motion clock. `tick` may be fractional for interpolated rendering.
    pub fn time_at(&self, tick: f64) -> f32 {
        (tick - self.started as f64).max(0.0) as f32 * DT
    }
}

impl MapDef {
    /// What is left of the arena when sudden death has closed it completely.
    pub const FINAL_HALF_SIZE: Vec2 = Vec2 { x: 3.5, y: 2.5 };

    /// Half extents of the area (centred on the origin) that is safe during sudden death: the
    /// whole arena at 0, [`MapDef::FINAL_HALF_SIZE`] at 1.
    pub fn safe_half_size(&self, closing: f32) -> Vec2 {
        self.half_size.lerp(Self::FINAL_HALF_SIZE, closing.clamp(0.0, 1.0))
    }
    /// Whether a blob here has been knocked out of the arena. Flying out of the top is forgiven
    /// for a while, since what goes up comes down.
    pub fn is_out(&self, p: Vec2) -> bool {
        p.x.abs() > self.half_size.x + self.kill_margin
            || p.y > self.half_size.y + self.kill_margin
            || p.y < -self.half_size.y * 3.0
    }
}

impl ZoneDef {
    pub fn contains(&self, p: Vec2) -> bool {
        (p.x - self.pos.x).abs() <= self.half.x && (p.y - self.pos.y).abs() <= self.half.y
    }
    /// Acceleration by wind `t` seconds after the map started. Gusts swell and die down, and leave
    /// about two fifths of the cycle calm.
    pub fn wind_at(&self, t: f32) -> Vec2 {
        let ZoneKind::Wind { push, gust } = self.kind else { return Vec2::ZERO };
        if gust <= 0.0 {
            return push;
        }
        push * ((t / gust * TAU).sin() * 2.0 + 0.6).clamp(0.0, 1.0)
    }
}

/// What the zones at some place add up to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ambience {
    /// Acceleration by wind.
    pub push: Vec2,
    /// Factor on gravity.
    pub gravity: f32,
    /// Share of the asker that is under water.
    pub water: f32,
}

impl MapDef {
    /// The effect of all zones on something of a certain size, `t` seconds after the map started.
    pub fn ambience(&self, p: Vec2, radius: f32, t: f32) -> Ambience {
        let mut out = Ambience { push: Vec2::ZERO, gravity: 1.0, water: 0.0 };
        for z in &self.zones {
            match z.kind {
                ZoneKind::Wind { .. } if z.contains(p) => out.push += z.wind_at(t),
                ZoneKind::Gravity { scale } if z.contains(p) => out.gravity *= scale,
                ZoneKind::Water if (p.x - z.pos.x).abs() <= z.half.x => {
                    let (top, bottom) = (z.pos.y - z.half.y, z.pos.y + z.half.y);
                    if p.y - radius < bottom {
                        let deep = (p.y + radius - top) / (2.0 * radius).max(0.01);
                        out.water = out.water.max(deep.clamp(0.0, 1.0));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

impl PortalDef {
    /// Vector in space -> the same as seen after passing from `end` to the other one.
    pub fn turn(&self, end: usize, v: Vec2) -> Vec2 {
        let angle = self.ends[1 - end].facing - self.ends[end].facing + std::f32::consts::PI;
        let (sin, cos) = angle.sin_cos();
        Vec2 { x: v.x * cos - v.y * sin, y: v.x * sin + v.y * cos }
    }
}

impl StaticDef {
    pub fn new(shape: Shape, pos: Vec2) -> Self {
        Self {
            shape,
            pos,
            rot: 0.0,
            surface: Surface::Normal,
            one_way: false,
            motion: None,
            belt: 0.0,
            crumble: None,
        }
    }
    /// Axis-aligned box from its centre and full size.
    pub fn block(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(Shape::rect(w, h), Vec2 { x, y })
    }
    pub fn rotated(mut self, rot: f32) -> Self {
        self.rot = rot;
        self
    }
    pub fn moving(mut self, motion: MotionDef) -> Self {
        self.motion = Some(motion);
        self
    }
    pub fn surface(mut self, surface: Surface) -> Self {
        self.surface = surface;
        self
    }
    pub fn one_way(mut self) -> Self {
        self.one_way = true;
        self
    }
    pub fn belt(mut self, speed: f32) -> Self {
        self.belt = speed;
        self
    }
    pub fn crumbling(mut self, delay: f32, gone: f32) -> Self {
        self.crumble = Some(CrumbleDef { delay, gone });
        self
    }
}

impl Shape {
    /// Square metres; 0 for polygons with less than three corners or with nonsense in them.
    pub fn area(&self) -> f32 {
        let area = match self {
            Shape::Ball { radius } => radius * radius * std::f32::consts::PI,
            Shape::Box { half } => half.x * half.y * 4.0,
            Shape::Poly { points } => {
                let next = |i: usize| points[(i + 1) % points.len()];
                let cross = |(i, a): (usize, &Vec2)| a.x * next(i).y - a.y * next(i).x;
                points.iter().enumerate().map(cross).sum::<f32>().abs() / 2.0
            }
        };
        if area.is_finite() { area } else { 0.0 }
    }
    /// Box from its full size.
    pub fn rect(w: f32, h: f32) -> Self {
        Shape::Box { half: Vec2 { x: w / 2.0, y: h / 2.0 } }
    }
}

impl PropDef {
    pub fn new(kind: PropKind, shape: Shape, pos: Vec2) -> Self {
        let material = match kind {
            PropKind::Crate | PropKind::Plank => Material::Wood,
            PropKind::Barrel
            | PropKind::ExplosiveBarrel
            | PropKind::ChainLink
            | PropKind::Spinner => Material::Metal,
            PropKind::Boulder => Material::Stone,
        };
        Self { kind, shape, pos, rot: 0.0, density: 1.0, hp: None, material }
    }
    pub fn material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }
    pub fn rotated(mut self, rot: f32) -> Self {
        self.rot = rot;
        self
    }
    pub fn hp(mut self, hp: f32) -> Self {
        self.hp = Some(hp);
        self
    }
    pub fn density(mut self, density: f32) -> Self {
        self.density = density;
        self
    }
}
