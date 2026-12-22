//! The map on the screen: drawn by the arena of the game, seen through a camera that can be
//! moved, and brought to life on request.

use crate::arena::Arena;
use crate::arena::edit::{self, Camera};
use crate::ui::kit::{V2, v2};
use crate::view::{Frame, PropView, View};
use godot::prelude::*;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use tumblefire_core::math::lerp_angle;
use tumblefire_core::protocol::*;
use tumblefire_core::sim::Sim;
use tumblefire_core::{DT, Vec2};

/// Pixels per metre.
const ZOOM: std::ops::RangeInclusive<f32> = 12.0..=220.0;

pub struct Stage {
    arena: Arena,
    view: View,
    /// Revision of the map in `view`.
    shown: Option<u64>,
    pub camera: Camera,
    /// Where it is going.
    target: Camera,
    run: Option<Run>,
}

/// Physics, without anybody there.
struct Run {
    sim: Sim,
    /// Of the previous tick.
    before: BTreeMap<PropId, (Vec2, f32)>,
    since: f64,
}

impl Stage {
    pub fn new(parent: Gd<Node>) -> Self {
        let camera = Camera { center: Vec2::ZERO, at: v2(960.0, 540.0), zoom: 40.0 };
        let mut arena = Arena::new(parent);
        arena.hide();
        let view = edit::view_of(MapDef::default());
        Self { arena, view, shown: None, camera, target: camera, run: None }
    }
    pub fn hide(&mut self) {
        self.arena.hide();
        self.shown = None;
    }

    // ------------------------------------------------------------ camera

    /// Shows all of a map in a part of the screen.
    pub fn fit(&mut self, map: &MapDef, area: Rect2, at_once: bool) {
        let mut c = Camera::whole(map, area.size);
        c.at = area.position + area.size / 2.0;
        self.target = c;
        if at_once {
            self.camera = c;
        }
    }
    /// Keeps what is under the mouse there.
    pub fn zoom(&mut self, at: V2, factor: f32) {
        let p = self.target.to_world(at);
        self.target.zoom = (self.target.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
        let off = self.target.to_world(at) - p;
        self.target.center = self.target.center - off;
        self.keep_near();
    }
    pub fn pan(&mut self, by: V2) {
        let by = by / self.target.zoom;
        let by = Vec2 { x: by.x, y: by.y };
        self.target.center = self.target.center - by;
        self.keep_near();
        self.camera = self.target;
    }
    /// Brings something into view.
    pub fn look_at(&mut self, p: Vec2) {
        self.target.center = p;
        self.keep_near();
    }
    fn keep_near(&mut self) {
        let far = self.view.map.def.half_size;
        let c = &mut self.target.center;
        c.x = c.x.clamp(-far.x - 4.0, far.x + 4.0);
        c.y = c.y.clamp(-far.y - 4.0, far.y + 4.0);
    }

    // ------------------------------------------------------------ physics

    pub fn running(&self) -> bool {
        self.run.is_some()
    }
    pub fn stop(&mut self) {
        if self.run.take().is_some() {
            self.shown = None;
        }
    }
    /// False if the map is too broken for that.
    pub fn start(&mut self, map: &MapDef) -> bool {
        let map = map.clone();
        let sim = quietly(|| Sim::new(map, 1));
        self.run = sim.map(|sim| Run { sim, before: BTreeMap::new(), since: 0.0 });
        self.shown = None;
        self.running()
    }

    // ------------------------------------------------------------ frame

    pub fn update(&mut self, dt: f64, map: &MapDef, rev: u64) {
        let k = 1.0 - (-dt as f32 * 16.0).exp();
        let (c, t) = (&mut self.camera, self.target);
        c.zoom = (c.zoom.ln() + (t.zoom.ln() - c.zoom.ln()) * k).exp();
        c.center = c.center.lerp(t.center, k);
        c.at += (t.at - c.at) * k;

        let changed = self.shown != Some(rev);
        if changed {
            self.shown = Some(rev);
            let mut map = map.clone();
            if self.run.is_none() {
                // Everything is where it was put, wherever on its way it will start.
                let motions = map.statics.iter_mut().map(|s| &mut s.motion);
                for m in motions.chain(map.hazards.iter_mut().map(|h| &mut h.motion)).flatten() {
                    m.phase = 0.0;
                }
                map.cannons.iter_mut().for_each(|c| c.phase = 0.0);
                // Full on, like the magnets.
                map.beams.iter_mut().for_each(|b| b.off = 0.0);
                map.magnets.iter_mut().for_each(|m| (m.flip, m.phase) = (0.0, 0.0));
            }
            self.view = edit::view_of(map);
        }
        let mut events = vec![];
        let mut frame = None;
        if let Some(run) = &mut self.run {
            match run.advance(dt) {
                Some(e) => {
                    events = e;
                    frame = Some(run.frame());
                }
                None => {
                    self.run = None;
                    self.shown = None;
                }
            }
        }
        let frame = frame.unwrap_or_else(|| edit::still(&self.view.map.def));
        self.arena.show_map(dt, &self.view, &frame, &events, changed, self.camera);
    }
}

impl Run {
    /// `None` if it broke down.
    fn advance(&mut self, dt: f64) -> Option<Vec<GameEvent>> {
        self.since = (self.since + dt / DT as f64).min(6.0);
        while self.since >= 1.0 {
            self.since -= 1.0;
            let sim = &mut self.sim;
            self.before = places(sim);
            quietly(|| sim.step())?;
        }
        Some(self.sim.drain_events())
    }

    fn frame(&self) -> Frame {
        let k = self.since as f32;
        let now = places(&self.sim);
        let props = self.sim.prop_states().into_iter().filter_map(|state| {
            let (pos, rot) = *now.get(&state.id)?;
            let old = self.before.get(&state.id).copied().unwrap_or((pos, rot));
            Some(PropView { state, pos: old.0.lerp(pos, k), rot: lerp_angle(old.1, rot, k) })
        });
        let tick = self.sim.tick() as f64 - self.sim.map().started as f64 - 1.0 + self.since;
        Frame {
            tick,
            present: tick,
            props: props.collect(),
            crumbles: self.sim.crumble_states(),
            plates: self.sim.plate_states(),
            bricks: self.sim.brick_states(),
            ..Default::default()
        }
    }
}

fn places(sim: &Sim) -> BTreeMap<PropId, (Vec2, f32)> {
    let of = |s: PropState| (s.id, (sim.prop_pos(s.id).unwrap_or(s.pos.get()), s.rot.get()));
    sim.prop_states().into_iter().map(of).collect()
}

/// Physics are not made for just any map.
fn quietly<T>(f: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}
