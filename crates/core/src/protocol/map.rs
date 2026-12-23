//! Maps as data. Sent in full, so clients can draw maps they have never seen.

use super::*;
use crate::{DT, math};
use std::f32::consts::TAU;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapDef {
    pub name: String,
    pub theme: Theme,
    /// Half extents of the visible arena, centred on the origin (normally 16 x 9).
    pub half_size: Vec2,
    /// Blobs that fall further than this below the arena are ringed out. At the sides, this is
    /// where their time starts to run: see [`MapDef::astray`] and [`MapDef::is_out`].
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
    pub cannons: Vec<CannonDef>,
    pub beams: Vec<BeamDef>,
    pub magnets: Vec<MagnetDef>,
    pub plates: Vec<PlateDef>,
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
    /// A fairground at night.
    Carnival,
    /// Made of sweets.
    Candy,
    /// A cave where mushrooms are the lamps.
    Fungus,
    /// The floor of a children's room.
    Playroom,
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
    /// Can be shot to pieces.
    pub brick: Option<BrickDef>,
}

/// See [`StaticDef::brick`]. Damage taken comes in [`Snapshot::bricks`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrickDef {
    /// A plain bullet does 28.
    pub hp: f32,
    /// Seconds until it is back, once blobs are out of the way; 0 = never.
    pub back: f32,
}

/// A barrel that swallows blobs and loose props and shoots them out again. Everything about it but
/// its load is a pure function of time since [`MapInstance::started`]. Whoever is inside can leave
/// early by jumping.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CannonDef {
    pub pos: Vec2,
    /// Direction it shoots in, radians.
    pub facing: f32,
    /// How far it swings to either side of that, radians. A full swing takes three shots.
    pub swing: f32,
    /// Seconds between shots.
    pub period: f32,
    /// Starting point within the cycle, 0..1.
    pub phase: f32,
    /// Speed of what it shoots, m/s.
    pub power: f32,
}

/// A laser between two points that hurts blobs, wears down props, sets off barrels and swallows
/// bullets. A pure function of time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeamDef {
    pub from: Vec2,
    pub to: Vec2,
    /// Seconds it is on and off for. Always on if `off` is 0.
    pub on: f32,
    pub off: f32,
    /// Starting point within the cycle, 0..1.
    pub phase: f32,
    /// Turns around `from`, rad/s.
    pub spin: f32,
    /// Per touch, at most twice a second.
    pub damage: f32,
}

/// Draws in blobs, props and bullets nearby, or pushes them away; metal feels it twice. A pure
/// function of time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MagnetDef {
    pub pos: Vec2,
    /// Nothing happens further away than this.
    pub radius: f32,
    /// Acceleration at the centre, m/s^2; half of that at the edge. Negative pushes.
    pub pull: f32,
    /// Seconds after which it turns from pulling to pushing and back; 0 = never.
    pub flip: f32,
    /// Starting point within the full cycle (twice `flip`), 0..1.
    pub phase: f32,
}

/// A button that moves platforms while a blob or prop is on it, or for a while after it was shot.
/// How far those are comes in [`Snapshot::plates`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlateDef {
    /// Middle of the button and half its size, like a bounce pad.
    pub pos: Vec2,
    pub half: Vec2,
    pub rot: f32,
    /// Seconds it stays down after being let go.
    pub hold: f32,
    /// Seconds the platforms need for the whole way.
    pub travel: f32,
    pub doors: Vec<DoorDef>,
}

/// A platform moved by a [`PlateDef`]. It cannot do anything else that involves moving or
/// vanishing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DoorDef {
    /// Index into [`MapDef::statics`].
    pub piece: u16,
    /// Where it goes, from where it is.
    pub offset: Vec2,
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
            0.5 - 0.5 * math::cos((t / self.period + self.phase) * TAU)
        } else {
            0.0
        };
        (pos + self.offset * k, rot + self.spin * t)
    }
}

impl CannonDef {
    /// Things with their middle this close to `pos` are inside.
    pub const REACH: f32 = 0.85;
    /// Direction it points in, `t` seconds after the map started.
    pub fn facing_at(&self, t: f32) -> f32 {
        self.facing + self.swing * math::sin((t / self.period + self.phase) / 3.0 * TAU)
    }
    /// How soon it will shoot, 0..1.
    pub fn charge_at(&self, t: f32) -> f32 {
        (t / self.period + self.phase).rem_euclid(1.0)
    }
    /// Whether it shoots in the step that ends at `t`.
    pub fn fires_at(&self, t: f32) -> bool {
        self.charge_at(t) < self.charge_at(t - DT)
    }
}

/// What a laser is up to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BeamPhase {
    /// Seconds until it goes on.
    Off(f32),
    /// Seconds since it went on.
    On(f32),
}

impl BeamDef {
    /// Half its thickness, m.
    pub const HALF: f32 = 0.12;
    /// Seconds for which it shows that it is about to go on.
    pub const WARNING: f32 = 0.7;

    pub fn phase_at(&self, t: f32) -> BeamPhase {
        if self.off <= 0.0 {
            return BeamPhase::On(t);
        }
        let cycle = self.on + self.off;
        let at = (t + self.phase * cycle).rem_euclid(cycle);
        if at < self.off { BeamPhase::Off(self.off - at) } else { BeamPhase::On(at - self.off) }
    }
    pub fn lit(&self, t: f32) -> bool {
        matches!(self.phase_at(t), BeamPhase::On(_))
    }
    /// Its two ends.
    pub fn ends_at(&self, t: f32) -> (Vec2, Vec2) {
        (self.from, self.from + (self.to - self.from).rotated(self.spin * t))
    }
}

impl MagnetDef {
    /// Share of `pull` that it has, -1..=1, `t` seconds after the map started.
    pub fn strength_at(&self, t: f32) -> f32 {
        if self.flip <= 0.0 {
            return 1.0;
        }
        (math::sin((t / self.flip * 0.5 + self.phase) * TAU) * 5.0).clamp(-1.0, 1.0)
    }
    /// Acceleration of something at `p`.
    pub fn accel_at(&self, p: Vec2, t: f32) -> Vec2 {
        let to = self.pos - p;
        let d = to.length();
        if d >= self.radius {
            return Vec2::ZERO;
        }
        // Calm in the very middle, or things would jitter around it.
        let share = (1.0 - 0.5 * d / self.radius) * (d / 0.5).min(1.0);
        to.normalize_or(Vec2::ZERO) * (self.pull * self.strength_at(t) * share)
    }
}

impl PlateDef {
    /// [`PlateState::open`] when the platforms are all the way there.
    pub fn whole(&self) -> u16 {
        crate::ticks(self.travel).max(1) as u16
    }
    /// How far a platform has got, `open` ticks into the way.
    pub fn shift(&self, door: &DoorDef, open: f32) -> Vec2 {
        let k = (open / self.whole() as f32).clamp(0.0, 1.0);
        door.offset * (k * k * (3.0 - 2.0 * k))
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
    /// How far beyond the side line one can still turn back, m.
    pub const SIDE_REACH: f32 = 8.0;
    /// How long one can stay beyond it in one go, s.
    pub const SIDE_SECONDS: f32 = 3.0;

    /// Whether a blob here is off the side of the arena. It has [`MapDef::SIDE_SECONDS`] to come
    /// back over the line.
    pub fn astray(&self, p: Vec2) -> bool {
        p.x.abs() > self.half_size.x + self.kill_margin
    }
    /// Whether a blob here has been knocked out of the arena for good. Falling is what does it;
    /// at the sides it takes to go [`MapDef::SIDE_REACH`] beyond the line. Flying out of the top
    /// is forgiven for a while, since what goes up comes down.
    pub fn is_out(&self, p: Vec2) -> bool {
        p.x.abs() > self.half_size.x + self.kill_margin + Self::SIDE_REACH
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
        push * (math::sin(t / gust * TAU) * 2.0 + 0.6).clamp(0.0, 1.0)
    }
}

/// What the zones at some place add up to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ambience {
    /// Acceleration by wind and magnets.
    pub push: Vec2,
    /// Factor on gravity.
    pub gravity: f32,
    /// Share of the asker that is under water.
    pub water: f32,
}

impl MapDef {
    /// Acceleration by magnets.
    pub fn magnetism(&self, p: Vec2, t: f32) -> Vec2 {
        self.magnets.iter().map(|m| m.accel_at(p, t)).fold(Vec2::ZERO, |a, b| a + b)
    }
    /// Whether there is anything that [`MapDef::ambience`] has to look at.
    pub fn calm(&self) -> bool {
        self.zones.is_empty() && self.magnets.is_empty()
    }
    /// The effect of all zones and magnets on something of a certain size, `t` seconds after the map started.
    pub fn ambience(&self, p: Vec2, radius: f32, t: f32) -> Ambience {
        let mut out = Ambience { push: self.magnetism(p, t), gravity: 1.0, water: 0.0 };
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
        v.rotated(angle)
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
            brick: None,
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
    pub fn brick(mut self, hp: f32, back: f32) -> Self {
        self.brick = Some(BrickDef { hp, back });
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
