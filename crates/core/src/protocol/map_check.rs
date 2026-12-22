//! What a map may contain. Built-in maps are held to it by a test; anything that comes from
//! elsewhere should go through [`MapDef::validate`] before a [`crate::sim::Sim`] sees it.

use super::*;

/// Limits on maps, for editors and for [`MapDef::validate`].
pub mod limits {
    use std::ops::RangeInclusive as R;
    pub const NAME: usize = 32;
    /// Half extents of the arena, m.
    pub const HALF_X: R<f32> = 10.0..=24.0;
    pub const HALF_Y: R<f32> = 6.0..=14.0;
    pub const KILL_MARGIN: R<f32> = 0.5..=6.0;
    pub const SPAWNS: R<usize> = 2..=16;
    /// Least distance between spawn points, m.
    pub const SPAWN_GAP: f32 = 1.1;
    pub const STATICS: usize = 80;
    pub const PROPS: usize = 48;
    pub const JOINTS: usize = 64;
    pub const BOUNCE_PADS: usize = 16;
    pub const HAZARDS: usize = 16;
    pub const ZONES: usize = 12;
    pub const PORTALS: usize = 4;
    /// Corners of a polygon.
    pub const CORNERS: R<usize> = 3..=12;
    /// Extent of a shape in any direction from its position, m, and its smallest thickness.
    pub const REACH: f32 = 40.0;
    pub const THICKNESS: f32 = 0.1;
    /// How far outside the arena positions may be, m.
    pub const OUTSIDE: f32 = 12.0;
    pub const DENSITY: R<f32> = 0.1..=8.0;
    pub const HP: R<f32> = 1.0..=2000.0;
    /// Seconds of a back-and-forth; 0 = does not move (it may still spin).
    pub const PERIOD: R<f32> = 1.0..=60.0;
    pub const SPIN: f32 = 12.0;
    /// Fastest that anything may move, m/s.
    pub const MOTION_SPEED: f32 = 16.0;
    pub const BELT: f32 = 12.0;
    pub const CRUMBLE_DELAY: R<f32> = 0.1..=5.0;
    pub const CRUMBLE_GONE: R<f32> = 0.5..=20.0;
    /// Launch speed of bounce pads, m/s.
    pub const LAUNCH: R<f32> = 5.0..=36.0;
    pub const HAZARD_DAMAGE: R<f32> = 0.0..=400.0;
    pub const HAZARD_KNOCKBACK: R<f32> = 0.0..=30.0;
    /// Acceleration, m/s^2.
    pub const WIND: f32 = 90.0;
    pub const GUST: R<f32> = 1.0..=20.0;
    pub const GRAVITY: R<f32> = -1.5..=2.0;
    /// Half the width of a portal, m. Blobs are up to 1 m in radius, normally 0.5.
    pub const PORTAL_HALF: R<f32> = 0.7..=3.0;
    pub const ROPE: R<f32> = 0.1..=30.0;
    pub const MOTOR_SPEED: f32 = 12.0;
    pub const TORQUE: R<f32> = 0.0..=5000.0;
}

/// Collects complaints.
#[derive(Default)]
struct Check(Vec<String>);

impl Check {
    fn that(&mut self, ok: bool, what: impl FnOnce() -> String) {
        if !ok {
            self.0.push(what());
        }
    }
    fn within(&mut self, v: f32, r: &std::ops::RangeInclusive<f32>, what: &str) {
        // NaN is in no range.
        self.that(r.contains(&v), || format!("{what}: {v} is not in {r:?}"));
    }
    fn count(&mut self, n: usize, max: usize, what: &str) {
        self.that(n <= max, || format!("{n} {what}, at most {max}"));
    }
}

impl MapDef {
    /// Whether the simulation can take this map, and somebody could play on it. All problems, in
    /// plain words, each starting with the element and its index.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        use limits as l;
        let mut c = Check::default();
        c.that((1..=l::NAME).contains(&self.name.chars().count()), || "name: length".into());
        c.within(self.half_size.x, &l::HALF_X, "half_size.x");
        c.within(self.half_size.y, &l::HALF_Y, "half_size.y");
        c.within(self.kill_margin, &l::KILL_MARGIN, "kill_margin");
        let half = self.half_size;
        let placed = |c: &mut Check, p: Vec2, what: &str| {
            c.within(p.x, &(-half.x - l::OUTSIDE..=half.x + l::OUTSIDE), &format!("{what}: x"));
            c.within(p.y, &(-half.y - l::OUTSIDE..=half.y + l::OUTSIDE), &format!("{what}: y"));
        };
        let angle = |c: &mut Check, a: f32, what: &str| {
            c.within(a, &(-100.0..=100.0), &format!("{what}: angle"));
        };
        let shape = |c: &mut Check, s: &Shape, what: &str| {
            let (thin, reach) = s.extent();
            c.within(thin, &(l::THICKNESS..=l::REACH * 2.0), &format!("{what}: thickness"));
            c.within(reach, &(l::THICKNESS / 2.0..=l::REACH), &format!("{what}: size"));
            if let Shape::Poly { points } = s {
                c.that(l::CORNERS.contains(&points.len()), || format!("{what}: corners"));
                c.that(s.is_convex(), || format!("{what}: not convex"));
            }
        };
        let motion = |c: &mut Check, m: &Option<MotionDef>, what: &str| {
            let Some(m) = m else { return };
            if m.offset != Vec2::ZERO || m.period != 0.0 {
                c.within(m.period, &l::PERIOD, &format!("{what}: period"));
                let speed = m.offset.length() * std::f32::consts::PI / m.period;
                c.within(speed, &(0.0..=l::MOTION_SPEED), &format!("{what}: speed"));
            }
            c.within(m.phase, &(-1.0..=1.0), &format!("{what}: phase"));
            c.within(m.spin, &(-l::SPIN..=l::SPIN), &format!("{what}: spin"));
        };

        c.count(self.statics.len(), l::STATICS, "statics");
        for (i, s) in self.statics.iter().enumerate() {
            let what = format!("static {i}");
            placed(&mut c, s.pos, &what);
            angle(&mut c, s.rot, &what);
            shape(&mut c, &s.shape, &what);
            motion(&mut c, &s.motion, &what);
            c.within(s.belt, &(-l::BELT..=l::BELT), &format!("{what}: belt"));
            if let Some(d) = s.crumble {
                c.within(d.delay, &l::CRUMBLE_DELAY, &format!("{what}: crumble delay"));
                c.within(d.gone, &l::CRUMBLE_GONE, &format!("{what}: crumble gone"));
            }
        }
        c.count(self.props.len(), l::PROPS, "props");
        for (i, p) in self.props.iter().enumerate() {
            let what = format!("prop {i}");
            placed(&mut c, p.pos, &what);
            angle(&mut c, p.rot, &what);
            shape(&mut c, &p.shape, &what);
            c.within(p.density, &l::DENSITY, &format!("{what}: density"));
            c.within(p.hp.unwrap_or(1.0), &l::HP, &format!("{what}: hp"));
        }
        c.count(self.joints.len(), l::JOINTS, "joints");
        for (i, j) in self.joints.iter().enumerate() {
            let what = format!("joint {i}");
            for (body, anchor) in [(j.a, j.anchor_a), (j.b, j.anchor_b)] {
                placed(&mut c, anchor, &what);
                if let BodyRef::Prop(p) = body {
                    c.that((p as usize) < self.props.len(), || format!("{what}: no prop {p}"));
                }
            }
            c.that(j.a != j.b, || format!("{what}: joins something with itself"));
            match j.kind {
                JointKind::Rope { length } => c.within(length, &l::ROPE, &format!("{what}: rope")),
                JointKind::Hinge { limits, motor } => {
                    if let Some((lo, hi)) = limits {
                        angle(&mut c, lo, &what);
                        angle(&mut c, hi, &what);
                        c.that(lo <= hi, || format!("{what}: limits are the wrong way around"));
                    }
                    if let Some(m) = motor {
                        let speeds = -l::MOTOR_SPEED..=l::MOTOR_SPEED;
                        c.within(m.speed, &speeds, &format!("{what}: motor speed"));
                        c.within(m.max_torque, &l::TORQUE, &format!("{what}: torque"));
                    }
                }
                JointKind::Weld => {}
            }
        }
        c.count(self.bounce_pads.len(), l::BOUNCE_PADS, "bounce pads");
        for (i, p) in self.bounce_pads.iter().enumerate() {
            let what = format!("bounce pad {i}");
            placed(&mut c, p.pos, &what);
            angle(&mut c, p.rot, &what);
            shape(&mut c, &Shape::Box { half: p.half }, &what);
            c.within(p.launch.length(), &l::LAUNCH, &format!("{what}: launch speed"));
        }
        c.count(self.hazards.len(), l::HAZARDS, "hazards");
        for (i, h) in self.hazards.iter().enumerate() {
            let what = format!("hazard {i}");
            placed(&mut c, h.pos, &what);
            angle(&mut c, h.rot, &what);
            shape(&mut c, &h.shape, &what);
            motion(&mut c, &h.motion, &what);
            c.within(h.damage_per_second, &l::HAZARD_DAMAGE, &format!("{what}: damage"));
            c.within(h.knockback, &l::HAZARD_KNOCKBACK, &format!("{what}: knockback"));
        }
        c.count(self.zones.len(), l::ZONES, "zones");
        for (i, z) in self.zones.iter().enumerate() {
            let what = format!("zone {i}");
            placed(&mut c, z.pos, &what);
            shape(&mut c, &Shape::Box { half: z.half }, &what);
            match z.kind {
                ZoneKind::Wind { push, gust } => {
                    c.within(push.length(), &(0.0..=l::WIND), &format!("{what}: push"));
                    c.that(gust == 0.0 || l::GUST.contains(&gust), || {
                        format!("{what}: gust: {gust} is neither 0 nor in {:?}", l::GUST)
                    });
                }
                ZoneKind::Gravity { scale } => {
                    c.within(scale, &l::GRAVITY, &format!("{what}: gravity"));
                }
                ZoneKind::Water => {}
            }
        }
        c.count(self.portals.len(), l::PORTALS, "portals");
        for (i, p) in self.portals.iter().enumerate() {
            let what = format!("portal {i}");
            c.within(p.half, &l::PORTAL_HALF, &format!("{what}: half width"));
            for e in &p.ends {
                placed(&mut c, e.pos, &what);
                angle(&mut c, e.facing, &what);
            }
            let gap = p.ends[0].pos.distance(p.ends[1].pos);
            c.that(gap >= 2.0, || format!("{what}: ends are too close together"));
        }

        let n = self.spawns.len();
        c.that(l::SPAWNS.contains(&n), || format!("{n} spawns, not in {:?}", l::SPAWNS));
        for (i, &s) in self.spawns.iter().enumerate().take(64) {
            c.that(s.x.is_finite() && s.y.is_finite(), || format!("spawn {i}: not a number"));
            let inside = s.x.abs() <= half.x && s.y.abs() <= half.y;
            c.that(inside, || format!("spawn {i}: outside of the arena"));
            let near = self.spawns[..i].iter().position(|o| o.distance(s) < l::SPAWN_GAP);
            c.that(near.is_none(), || format!("spawn {i}: too close to {}", near.unwrap_or(0)));
        }
        if c.0.is_empty() { Ok(()) } else { Err(c.0) }
    }
}

impl Shape {
    /// Smallest width in any direction, and the distance of its furthest point from the origin.
    pub fn extent(&self) -> (f32, f32) {
        match self {
            Shape::Ball { radius } => (radius * 2.0, *radius),
            Shape::Box { half } => (half.x.min(half.y) * 2.0, half.length()),
            Shape::Poly { points } => {
                let widths = edges(points).map(|(a, b)| {
                    let n = Vec2 { x: a.y - b.y, y: b.x - a.x }.normalize_or(Vec2::ZERO);
                    points.iter().map(|&p| (p - a).dot(n).abs()).fold(0.0, f32::max)
                });
                let reach = points.iter().map(|p| p.length());
                // `max` and `min` lose NaN, sums do not.
                let bad = points.iter().map(|p| p.x + p.y).sum::<f32>() * 0.0;
                (widths.fold(f32::MAX, f32::min) + bad, reach.fold(0.0, f32::max) + bad)
            }
        }
    }
    /// Polygons have to be. Either winding is fine.
    pub fn is_convex(&self) -> bool {
        let Shape::Poly { points } = self else { return true };
        let n = points.len();
        let turns: Vec<f32> = (0..n)
            .map(|i| {
                let (a, b, c) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
                (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)
            })
            .collect();
        turns.iter().all(|&t| t >= -1e-4) || turns.iter().all(|&t| t <= 1e-4)
    }
}

fn edges(points: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> {
    (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::vec2;

    #[test]
    fn nonsense_is_refused_with_reasons() {
        let good = crate::maps::all().swap_remove(0);
        let bad = |change: fn(&mut MapDef), word: &str| {
            let mut map = good.clone();
            change(&mut map);
            let errors = map.validate().expect_err(word);
            assert!(errors.iter().any(|e| e.contains(word)), "{word}: {errors:?}");
        };
        bad(|m| m.name.clear(), "name");
        bad(|m| m.half_size.x = f32::NAN, "half_size");
        bad(|m| m.statics[1].pos.x = f32::INFINITY, "static 1");
        bad(|m| m.statics[0].shape = Shape::Poly { points: vec![] }, "corners");
        bad(
            |m| {
                let points = vec![vec2(-1.0, 0.0), vec2(0.0, 0.1), vec2(1.0, 0.0), vec2(0.0, 2.0)];
                let mut dented = points.clone();
                dented[1].y = 0.5;
                m.statics[0].shape = Shape::Poly { points: dented };
            },
            "convex",
        );
        bad(|m| m.props[0].density = 0.0, "density");
        bad(|m| m.joints[0].b = BodyRef::Prop(999), "no prop 999");
        bad(|m| m.spawns.truncate(1), "spawns");
        bad(|m| m.spawns[1] = m.spawns[0], "too close");
        bad(|m| m.statics = vec![m.statics[0].clone(); 500], "at most");
        bad(
            |m| {
                let ends = [PortalEnd { pos: Vec2::ZERO, facing: 0.0 }; 2];
                m.portals.push(PortalDef { ends, half: 1.0 });
            },
            "portal 0",
        );
    }
}
