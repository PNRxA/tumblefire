//! Small pictures of maps, painted by the same code as the arena itself.

use super::brush::{Brush, Xf, fade, mix, px, rgb};
use super::layers::{Layer, additive};
use super::terrain::Terrain;
use super::theme::{self, Palette};
use super::{SCREEN, backdrop, elements, fit, props};
use crate::style::colors::{self, Site};
use crate::style::finish::{self, Pass};
use godot::prelude::*;
use tumblefire_core::protocol::MapDef;

/// A map as it looks when a round starts, `width` pixels wide and 9/16 of that high. Shown for as
/// long as it exists, below other children of the canvas item it is on.
pub struct Picture {
    _layers: [Layer; 5],
}

impl Picture {
    pub fn new(parent: Rid, map: &MapDef, width: f32) -> Self {
        let mut terrain = Terrain::new(map);
        terrain.update(0.0, &[], &[], &[], 0.0);
        let scenery = theme::scenery(map.theme);
        let [mut back, mut cast, mut ground, mut main, mut glow] = <[Brush; 5]>::default();
        // Dots are too small to see in a picture of this size: flat tints instead.
        let (mut tint, mut wash) = <(Brush, Brush)>::default();
        backdrop::paint_far(&mut back, map.theme, &scenery);
        backdrop::paint_moving(&mut back, map.theme, &scenery, 0.0);
        backdrop::paint_near(&mut back, map.theme, &scenery);
        print(&mut back, &colors::site(map.theme), &scenery);
        elements::paint_zones(&mut cast, &mut tint, &mut glow, map, 0.0, 0.0);
        elements::paint_fields(&mut cast, &mut tint, &mut glow, map, 0.0, 0.0);
        cast.append(&flat(tint), Xf::IDENTITY);
        terrain.paint_hazards(&mut cast, &mut glow, 0.0);
        terrain.paint_static(&mut cast, &mut ground);
        terrain.paint_moving(&mut cast, &mut ground, None, 0.0);
        elements::paint_portals(&mut main, &mut glow, map, &[], 0.0);
        terrain.paint_pads(&mut cast, &mut main, &mut glow, 9.0);
        elements::paint_plates(&mut main, &mut glow, map, &[]);
        elements::paint_magnets(&mut main, &mut glow, map, 0.0, 0.0);
        let fired = vec![99.0; map.cannons.len()]; // seconds ago
        elements::paint_cannons(&mut main, &mut glow, map, &fired, 0.0);
        let props = main.points.len();
        props::paint_all(map, terrain.palette.line, &mut cast, &mut main);
        main.wear(props);
        elements::paint_cannon_fronts(&mut main, map, &fired, 0.0);
        elements::paint_beams(&mut main, &mut glow, map, 0.0, 0.0);
        elements::paint_water(&mut main, &mut wash, &mut glow, map, &terrain, 0.0);
        main.append(&flat(wash), Xf::IDENTITY);

        let k = width / SCREEN.x;
        let at = |scale: f32| {
            let middle = SCREEN * 0.5 * k;
            Transform2D::from_angle_scale_skew_origin(0.0, Vector2::ONE * scale, 0.0, middle)
        };
        let world = at(k * fit(px(map.half_size)));
        let far = Layer::new(parent, 0);
        far.set_transform(at(k));
        far.show(&back);
        let concrete = finish::material(Pass::Concrete).upcast();
        let shadow = Layer::new(parent, 1);
        let solid = Layer::new(parent, 2).with_material(concrete);
        let near = Layer::new(parent, 3);
        let light = Layer::new(parent, 4).with_material(additive());
        for (layer, brush) in [(&shadow, &cast), (&solid, &ground), (&near, &main), (&light, &glow)]
        {
            layer.set_transform(world);
            layer.show(brush);
        }
        Self { _layers: [far, shadow, solid, near, light] }
    }
}

/// What dots look like from afar.
fn flat(mut dots: Brush) -> Brush {
    dots.colors.iter_mut().for_each(|c| *c = fade(*c, 0.7));
    dots
}

/// What the shader of the billboard does to the scenery, without its details, which would be too
/// small to see here.
fn print(b: &mut Brush, site: &Site, scenery: &Palette) {
    let (paper, ink) = (rgb(site.paper), rgb(site.ink));
    let lo = colors::brightness(scenery.near) * 0.7;
    let hi = colors::brightness(theme::lightest(scenery)) * 1.05;
    for c in &mut b.colors {
        let tone = ((colors::brightness(*c) - lo) / (hi - lo).max(0.05)).clamp(0.0, 1.0);
        *c = Color { a: c.a, ..mix(mix(ink, paper, 0.15), paper, tone) };
    }
}
