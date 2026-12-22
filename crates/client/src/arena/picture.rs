//! Small pictures of maps, painted by the same code as the arena itself.

use super::brush::{Brush, px};
use super::layers::{Layer, additive};
use super::terrain::Terrain;
use super::{SCREEN, backdrop, elements, fit, props};
use godot::prelude::*;
use tumblefire_core::protocol::MapDef;

/// A map as it looks when a round starts, `width` pixels wide and 9/16 of that high. Shown for as
/// long as it exists, below other children of the canvas item it is on.
pub struct Picture {
    _layers: [Layer; 3],
}

impl Picture {
    pub fn new(parent: Rid, map: &MapDef, width: f32) -> Self {
        let mut terrain = Terrain::new(map);
        terrain.update(0.0, &[], &[], &[], 0.0);
        let [mut back, mut cast, mut main, mut glow] = <[Brush; 4]>::default();
        backdrop::paint_far(&mut back, map.theme, &terrain.palette);
        backdrop::paint_moving(&mut back, map.theme, &terrain.palette, 0.0);
        backdrop::paint_near(&mut back, map.theme, &terrain.palette);
        elements::paint_zones(&mut cast, &mut glow, map, 0.0, 0.0);
        elements::paint_fields(&mut cast, &mut glow, map, 0.0, 0.0);
        terrain.paint_hazards(&mut cast, &mut glow, 0.0);
        terrain.paint_static(&mut cast, &mut main);
        terrain.paint_moving(&mut cast, &mut main, 0.0);
        elements::paint_portals(&mut main, &mut glow, map, &[], 0.0);
        terrain.paint_pads(&mut cast, &mut main, &mut glow, 9.0);
        elements::paint_plates(&mut main, &mut glow, map, &[]);
        elements::paint_magnets(&mut main, &mut glow, map, 0.0, 0.0);
        let fired = vec![99.0; map.cannons.len()]; // seconds ago
        elements::paint_cannons(&mut main, &mut glow, map, &fired, 0.0);
        props::paint_all(map, terrain.palette.line, &mut cast, &mut main);
        elements::paint_cannon_fronts(&mut main, map, &fired, 0.0);
        elements::paint_beams(&mut main, &mut glow, map, 0.0, 0.0);
        elements::paint_water(&mut main, &mut glow, map, &terrain, 0.0);

        let k = width / SCREEN.x;
        let at = |scale: f32| {
            let middle = SCREEN * 0.5 * k;
            Transform2D::from_angle_scale_skew_origin(0.0, Vector2::ONE * scale, 0.0, middle)
        };
        let world = at(k * fit(px(map.half_size)));
        let far = Layer::new(parent, 0);
        far.set_transform(at(k));
        far.show(&back);
        let near = Layer::new(parent, 1);
        near.set_transform(world);
        cast.append(&main, super::brush::Xf::IDENTITY);
        near.show(&cast);
        let light = Layer::new(parent, 2).with_material(additive());
        light.set_transform(world);
        light.show(&glow);
        Self { _layers: [far, near, light] }
    }
}
