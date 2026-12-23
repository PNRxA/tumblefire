//! Coarse path distances, so that bots go around walls rather than hug them.

use super::arena::{Arena, Touch};
use crate::Vec2;
use crate::math::vec2;
use crate::protocol::{PortalEnd, Tick};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

const UNREACHED: u32 = u32::MAX;
/// Costs are in tenths of a metre.
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;
/// Rising through a cell that no jump gets to.
const CLIMB: u32 = 30;
/// Cells above the ground that a jump covers.
const JUMP_CELLS: usize = 3;

/// About what it takes to look at a cell and all around it, in terms of [`Arena::work`].
const CELL_WORK: u64 = 40;

#[derive(Clone, Copy)]
struct Cell {
    free: bool,
    /// Whether one could plausibly move upwards here.
    climbable: bool,
}

/// The arena in squares of one metre: where one can be, and get up from.
pub struct Grid {
    /// Identifies the map.
    pub(super) started: Tick,
    w: usize,
    h: usize,
    cells: Vec<Cell>,
    /// Pairs of cells that portals connect.
    links: Vec<(usize, usize)>,
}

/// The walking/jumping distance to a goal from every cell.
pub struct Nav {
    grid: Arc<Grid>,
    dist: Vec<u32>,
}

impl Grid {
    pub(super) fn new(arena: &Arena) -> Self {
        let half = arena.map.def.half_size;
        let (w, h) = ((half.x * 2.0).ceil() as usize, (half.y * 2.0).ceil() as usize);
        let mut grid = Self {
            started: arena.map.started,
            w: w.clamp(1, 200),
            h: h.clamp(1, 200),
            cells: vec![],
            links: vec![],
        };
        // Moving things and props come and go; the planner deals with them.
        let (mut floor, mut wall) = (vec![], vec![]);
        for i in 0..grid.w * grid.h {
            let p = grid.center(i);
            // The nearest of all, and of those that nobody gets through.
            let (mut any, mut hard): (Option<Touch>, Option<Touch>) = (None, None);
            arena.each_touch(p, 0.0, 1.0, |touch, solid| {
                let nearer = |than: Option<Touch>| than.is_none_or(|t| touch.dist < t.dist);
                if !solid.prop && nearer(any) {
                    any = Some(touch);
                }
                if !solid.prop && !solid.moving && !solid.one_way && nearer(hard) {
                    hard = Some(touch);
                }
            });
            let free = hard.is_none_or(|t| t.dist >= 0.4) && !arena.in_hazard(p, 0.0, 0.4);
            grid.cells.push(Cell { free, climbable: false });
            floor.push(any.is_some_and(|t| t.dist < 0.9 && t.normal.y < -0.6));
            wall.push(hard.is_some_and(|t| t.normal.x.abs() > 0.8));
        }
        for (i, cell) in grid.cells.iter_mut().enumerate() {
            let mut below = (0..=JUMP_CELLS).filter_map(|k| floor.get(i + k * grid.w));
            cell.climbable = wall[i] || below.any(|&f| f);
        }
        for i in 0..grid.cells.len() {
            // Swimming, updrafts, and places where up is down.
            let a = arena.ambience(grid.center(i), 0.5, 0.0);
            let lifts = a.water > 0.5 || a.gravity < 0.2 || a.push.y < -20.0;
            grid.cells[i].climbable |= lifts;
        }
        for portal in &arena.map.def.portals {
            let cell = |e: PortalEnd| {
                let (x, y) = grid.cell_at(e.pos + Vec2::from_angle(e.facing) * 0.7);
                y * grid.w + x
            };
            let (a, b) = (cell(portal.ends[0]), cell(portal.ends[1]));
            grid.links.extend([(a, b), (b, a)]);
        }
        grid
    }

    fn center(&self, i: usize) -> Vec2 {
        let (x, y) = ((i % self.w) as f32, (i / self.w) as f32);
        vec2(x + 0.5 - self.w as f32 / 2.0, y + 0.5 - self.h as f32 / 2.0)
    }

    fn cell_at(&self, p: Vec2) -> (usize, usize) {
        let clamp = |v: f32, n: usize| (v + n as f32 / 2.0).floor().clamp(0.0, n as f32 - 1.0);
        (clamp(p.x, self.w) as usize, clamp(p.y, self.h) as usize)
    }

    fn neighbours(&self, i: usize) -> impl Iterator<Item = (usize, i32, i32)> + use<> {
        let (w, h) = (self.w as i32, self.h as i32);
        let (x, y) = (i as i32 % w, i as i32 / w);
        (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| (dx, dy))).filter_map(move |(dx, dy)| {
            let (nx, ny) = (x + dx, y + dy);
            let ok = (dx, dy) != (0, 0) && nx >= 0 && ny >= 0 && nx < w && ny < h;
            ok.then_some(((ny * w + nx) as usize, dx, dy))
        })
    }
}

impl Nav {
    pub fn new(arena: &Arena) -> Self {
        let grid = arena.grid();
        Self { dist: vec![UNREACHED; grid.cells.len()], grid }
    }

    /// Whether it is about this map.
    pub fn fits(&self, arena: &Arena) -> bool {
        self.grid.started == arena.map.started
    }

    /// Recomputes all distances (Dijkstra from the goal outwards).
    pub fn set_goal(&mut self, goal: Vec2, arena: &Arena) {
        let grid = &*self.grid;
        self.dist.fill(UNREACHED);
        // The goal itself may be inside something, e.g. next to a wall: start from what is near.
        let (gx, gy) = grid.cell_at(goal);
        let start = gy * grid.w + gx;
        let mut heap = BinaryHeap::new();
        for i in std::iter::once(start).chain(grid.neighbours(start).map(|(i, ..)| i)) {
            if i == start || grid.cells[i].free {
                self.dist[i] = (grid.center(i).distance(goal) * 10.0) as u32;
                heap.push(Reverse((self.dist[i], i)));
            }
        }
        while let Some(Reverse((d, i))) = heap.pop() {
            if d > self.dist[i] {
                continue;
            }
            arena.charge(CELL_WORK);
            let linked =
                grid.links.iter().filter(|(from, _)| *from == i).map(|&(_, to)| (to, 1, 0));
            for (n, dx, dy) in grid.neighbours(i).chain(linked) {
                if !grid.cells[n].free {
                    continue;
                }
                let mut cost = d + if dx != 0 && dy != 0 { DIAGONAL } else { STRAIGHT };
                // We are walking backwards: whoever follows the path goes from `n` up to `i`.
                if dy > 0 && !grid.cells[i].climbable {
                    cost += CLIMB;
                }
                if cost < self.dist[n] {
                    self.dist[n] = cost;
                    heap.push(Reverse((cost, n)));
                }
            }
        }
    }

    /// Metres to the goal set last, or `None` if there is no way.
    pub fn distance(&self, p: Vec2) -> Option<f32> {
        let grid = &*self.grid;
        let (x, y) = grid.cell_at(p);
        let here = y * grid.w + x;
        std::iter::once(here)
            .chain(grid.neighbours(here).map(|(i, ..)| i))
            .filter(|&i| self.dist[i] != UNREACHED)
            .map(|i| self.dist[i] as f32 / 10.0 + grid.center(i).distance(p))
            .min_by(f32::total_cmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::*;

    #[test]
    fn walks_around_walls() {
        let def = MapDef {
            half_size: vec2(16.0, 9.0),
            // Floor, and a wall in the middle with a gap at the top.
            statics: vec![
                StaticDef::block(0.0, 8.5, 32.0, 1.0),
                StaticDef::block(0.0, 2.0, 1.0, 12.0),
            ],
            ..Default::default()
        };
        let map = MapInstance { started: 0, def };
        let arena = Arena::new(&map, 0, 0.0, &[], &[], std::iter::empty());
        let mut nav = Nav::new(&arena);
        nav.set_goal(vec2(3.0, 7.0), &arena);
        assert!(nav.distance(vec2(8.0, 7.0)).unwrap() < 7.0);
        assert!(nav.distance(vec2(-3.0, 7.0)).unwrap() > 15.0);
    }
}
