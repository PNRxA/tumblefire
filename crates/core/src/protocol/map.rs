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

impl StaticDef {
    pub fn new(shape: Shape, pos: Vec2) -> Self {
        Self { shape, pos, rot: 0.0, surface: Surface::Normal, one_way: false, motion: None }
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
}

impl Shape {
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
