//! Built-in maps. All but one (which is tall) are 32 x 18 m around the origin with y pointing down, and have something to
//! stand on inside the box that sudden death leaves ([`MapDef::FINAL_HALF_SIZE`]).
//!
//! `cargo run -p tumblefire-core --example map_preview -- out_dir` draws them all.

mod build;
mod contraptions;
mod share;
mod validate;

pub use share::{ShareError, decode_draft, decode_share, encode_share, from_base64, to_base64};
pub use validate::{MapError, MapPart, limits, problems, validate, validate_fully};

use crate::math::vec2;
use crate::protocol::*;
use build::*;

/// Stable name of a map for settings: "Hot Crossing" is `hot-crossing`.
pub fn slug(name: &str) -> String {
    let words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.map(str::to_lowercase).collect::<Vec<_>>().join("-")
}

/// Maps in rotation order.
pub fn all() -> Vec<MapDef> {
    vec![
        proving_ground(),
        siege_works(),
        hot_crossing(),
        old_mill(),
        cold_storage(),
        tilt(),
        cutting_room(),
        loose_moorings(),
        picnic(),
        cloud_nine(),
        lost_luggage(),
        the_pier(),
        topsy_turvy(),
        low_tide(),
        contraptions::big_top(),
        contraptions::toy_soldiers(),
        contraptions::sugar_rush(),
        contraptions::night_shift(),
        contraptions::spore_score(),
        contraptions::pressing_matters(),
        contraptions::polar_opposites(),
        contraptions::tea_for_two(),
    ]
}

/// A bit of everything: seesaw in the middle, drifting platforms, pits at both ends.
fn proving_ground() -> MapDef {
    let mut m = Builder::new("Proving Ground", Theme::Dusk);
    m.fixed(slab(0.0, 7.0, 24.0, 2.0));
    m.fixed_pair(StaticDef::block(-15.5, -0.5, 1.0, 9.0));
    m.fixed_pair(slab(-8.0, 3.9, 5.0, 0.5));
    m.fixed(ledge(0.0, -3.4, 4.5));
    // Ramps, rising towards the pits.
    let ramp = Shape::Poly { points: vec![vec2(-1.5, 1.0), vec2(-1.5, -0.2), vec2(1.5, 1.0)] };
    m.fixed_pair(StaticDef::new(ramp, vec2(-10.5, 6.0)));
    m.fixed_pair(ledge(-11.5, -0.4, 3.0).moving(motion(4.5, 0.0, 8.0, 0.0)));

    let seesaw = m.prop(plank(0.0, 2.2, 6.5, 0.35));
    m.pin(seesaw, vec2(0.0, 0.0), Some((-0.45, 0.45)), None);
    m.prop_pair(crate_on(-3.2, 7.0, 1.1));
    m.prop(crate_on(3.2, 5.88, 1.0));
    m.prop_pair(crate_on(-8.6, 3.9, 1.0));
    m.prop_pair(barrel_on(-5.2, 7.0, PropKind::ExplosiveBarrel));

    m.spawn_pairs(&[(-7.0, 3.2), (-7.4, 6.3), (-1.4, 6.3), (-1.4, -4.1)]);
    m.finish()
}

/// Seesaws under ledges with boulders: roll one off and whoever stands on the other end flies.
fn siege_works() -> MapDef {
    let mut m = Builder::new("Siege Works", Theme::Desert);
    // Castle mound in the middle, with a slot on either side to fall into.
    m.fixed(slab(0.0, 2.3, 6.0, 7.0));
    m.fixed_pair(slab(-10.4, 6.4, 11.2, 3.0));
    // Battlements.
    m.fixed_pair(slab(-2.7, 1.7, 0.6, 0.6));
    m.fixed_pair(slab(-13.6, -1.8, 4.8, 0.5));
    m.fixed_pair(slab(-15.75, 0.4, 0.5, 6.0));
    m.fixed_pair(ledge(-6.0, 2.1, 3.0));
    m.fixed_pair(ledge(-6.6, -4.2, 3.4));
    m.fixed(ledge(0.0, -1.0, 5.0));

    for i in m.prop_pair(plank(-9.6, 5.2, 7.4, 0.35)) {
        m.pin(i, vec2(0.0, 0.0), Some((-0.32, 0.32)), None);
    }
    m.prop_pair(boulder(-12.1, -2.56, 0.75));
    m.prop_pair(crate_on(-13.9, -1.8, 0.95));
    m.prop_pair(barrel_on(-6.0, 2.1, PropKind::Barrel));
    m.prop(crate_on(0.0, 2.3, 1.0));
    m.prop(barrel_on(0.0, -1.0, PropKind::ExplosiveBarrel));

    m.spawn_pairs(&[(-15.0, -2.5), (-1.4, 1.5), (-6.6, -4.9), (-5.3, 5.7), (-1.7, -1.7)]);
    m.finish()
}

/// Rope bridges over a lake of lava, with wrecking balls overhead. The planks can be shot out.
fn hot_crossing() -> MapDef {
    let mut m = Builder::new("Hot Crossing", Theme::Foundry);
    m.lava(0.0, 7.6, 25.0);
    let cliff = vec![vec2(-2.75, -3.6), vec2(2.0, -3.6), vec2(1.0, 5.0), vec2(-2.75, 5.0)];
    m.fixed_pair(StaticDef::new(Shape::Poly { points: cliff }, vec2(-13.25, 6.4)));
    let pillar = vec![vec2(-2.4, -3.8), vec2(2.4, -3.8), vec2(1.6, 5.4), vec2(-1.6, 5.4)];
    m.fixed(StaticDef::new(Shape::Poly { points: pillar }, vec2(0.0, 6.0)));
    m.fixed_pair(ledge(-6.6, -0.8, 3.6));
    m.fixed_pair(slab(-14.6, -0.4, 2.8, 0.45));
    m.fixed(ledge(0.0, -3.4, 4.6));

    m.bridge(vec2(-11.05, 2.95), vec2(-2.6, 2.35), 6, 0.9, Some(110.0));
    m.bridge(vec2(2.6, 2.35), vec2(11.05, 2.95), 6, 0.9, Some(110.0));
    for (x, i) in [-6.6, 6.6].into_iter().zip(m.prop_pair(boulder(-6.6, -4.4, 0.8))) {
        m.hang(i, vec2(0.0, 0.0), vec2(x, -9.0));
    }
    m.prop(crate_on(0.0, 2.2, 1.0));
    m.prop_pair(crate_on(-14.8, -0.4, 0.95));
    m.prop(barrel_on(0.0, -3.4, PropKind::ExplosiveBarrel));

    m.spawn_pairs(&[(-14.8, 2.1), (-12.4, 2.1), (-1.5, 1.5), (-7.4, -1.5), (-1.5, -4.1)]);
    m.finish()
}

/// A windmill that swats jumpers and two water wheels to ride.
fn old_mill() -> MapDef {
    let mut m = Builder::new("Old Mill", Theme::Meadow);
    m.fixed(slab(0.0, 2.2, 7.0, 7.0));
    m.fixed_pair(slab(-10.6, 4.9, 10.0, 4.5));
    m.fixed_pair(ledge(-5.4, -0.8, 2.4));
    m.fixed_pair(ledge(-14.3, 1.7, 2.6));
    m.fixed_pair(ledge(-8.2, -4.0, 4.0));

    m.windmill(0.0, -2.9, 3.4, 0.45, 1.5);
    m.windmill(-10.0, 1.0, 2.2, 0.35, -1.1);
    m.windmill(10.0, 1.0, 2.2, 0.35, 1.1);
    m.prop_pair(crate_on(-6.8, 4.9, 1.1));
    m.prop_pair(crate_on(-8.8, -4.0, 0.9));
    m.prop_pair(barrel_on(-14.6, 4.9, PropKind::ExplosiveBarrel));
    m.prop_pair(barrel_on(-2.6, 2.2, PropKind::Barrel));

    m.spawn_pairs(&[(-1.2, 1.5), (-13.0, 4.2), (-14.3, 1.0), (-7.2, -4.7), (-5.4, -1.5)]);
    m.finish()
}

/// Icy warehouse, stacked with crates, glass and things that really should not be stored together.
fn cold_storage() -> MapDef {
    let mut m = Builder::new("Cold Storage", Theme::Glacier);
    m.fixed(slab(0.0, 7.2, 32.0, 2.0).surface(Surface::Ice));
    m.fixed_pair(slab(-15.6, -2.6, 0.8, 9.8));
    m.fixed(slab(0.0, 2.2, 5.0, 0.5));
    m.fixed_pair(ledge(-10.2, 3.9, 5.6));
    m.fixed_pair(ledge(-12.2, 0.6, 5.2));
    m.fixed(ledge(0.0, -1.0, 3.4));

    // Crate towers with a surprise inside.
    for x in [-5.4_f32, 5.4] {
        m.prop(crate_on(x - 1.1, 7.2, 1.05));
        m.prop(barrel_on(x, 7.2, PropKind::ExplosiveBarrel));
        m.prop(crate_on(x + 1.1, 7.2, 1.05));
        m.prop(crate_on(x - 0.55, 6.14, 1.05));
        m.prop(crate_on(x + 0.55, 6.14, 1.05));
        m.prop(crate_on(x, 5.08, 1.05));
    }
    // Slippery blocks of ice.
    m.prop_pair(crate_on(-12.6, 7.2, 1.2).material(Material::Ice).density(0.9).hp(90.0));
    m.prop(crate_on(0.0, 7.2, 1.3).material(Material::Ice).density(0.9).hp(90.0));
    // Window panes on the shelves.
    let pane = |x: f32, floor: f32| {
        PropDef::new(PropKind::Plank, Shape::rect(0.3, 1.9), vec2(x, floor - 0.96))
            .material(Material::Glass)
            .density(1.0)
            .hp(12.0)
    };
    m.prop_pair(pane(-9.0, 3.9));
    m.prop_pair(pane(-10.4, 0.6));
    m.prop_pair(barrel_on(-12.2, 3.9, PropKind::ExplosiveBarrel));
    m.prop_pair(crate_on(-13.9, 0.6, 0.95));
    m.prop_pair(barrel_on(-1.95, 2.2, PropKind::Barrel));
    // Crane loads.
    for (x, i) in [-6.4, 6.4].into_iter().zip(m.prop_pair(plank(-6.4, -2.2, 3.2, 0.35))) {
        m.hang(i, vec2(-1.5, 0.0), vec2(x - 0.9, -9.0));
        m.hang(i, vec2(1.5, 0.0), vec2(x + 0.9, -9.0));
    }

    m.spawn_pairs(&[(-0.6, 1.5), (-10.9, 3.2), (-12.2, -0.1), (-9.0, 6.5), (-1.2, -1.7)]);
    m.finish()
}

/// Pinball: rubber bumpers, launch pads, and a drain in the middle.
fn tilt() -> MapDef {
    let mut m = Builder::new("Tilt", Theme::Neon);
    // Floor sloping down into the drain.
    let floor = vec![vec2(-6.9, -1.3), vec2(6.9, 0.9), vec2(6.9, 2.4), vec2(-6.9, 2.4)];
    m.fixed_pair(StaticDef::new(Shape::Poly { points: floor }, vec2(-9.1, 6.6)));
    m.fixed_pair(StaticDef::block(-15.7, -1.0, 0.6, 12.6));
    m.fixed(ledge(0.0, 2.0, 4.2));
    m.fixed_pair(ledge(-8.6, 2.2, 4.4));
    m.fixed_pair(ledge(-13.2, -0.9, 3.6));
    m.fixed_pair(ledge(-4.6, -5.2, 2.6));

    let bumper = |x: f32, y: f32, radius: f32| {
        StaticDef::new(Shape::Ball { radius }, vec2(x, y)).surface(Surface::Rubber)
    };
    m.fixed_pair(bumper(-4.9, -0.9, 0.9));
    m.fixed(bumper(0.0, -3.4, 1.1));
    m.fixed_pair(bumper(-9.4, -4.0, 0.8));
    // Slingshots above the drain.
    m.fixed_pair(StaticDef::block(-4.4, 4.3, 2.2, 0.35).rotated(0.5).surface(Surface::Rubber));

    m.pad_pair(-13.2, 5.75, 1.8, 0.158, vec2(5.0, -21.0));
    m.pad_pair(-7.0, 2.2, 1.0, 0.0, vec2(0.0, -19.0));
    m.pad(0.0, 2.0, 1.2, 0.0, vec2(0.0, -15.0));

    let ball = |x: f32, y: f32| {
        PropDef::new(PropKind::Boulder, Shape::Ball { radius: 0.55 }, vec2(x, y))
            .material(Material::Rubber)
            .density(0.8)
    };
    m.prop_pair(ball(-10.1, 1.6));
    m.prop_pair(ball(-14.0, -1.5));

    m.spawn_pairs(&[(-1.5, 1.3), (-8.5, 1.5), (-12.4, -1.6), (-4.6, -5.9), (-10.4, 4.9)]);
    m.finish()
}

/// Lifts and shuttles between saw blades.
fn cutting_room() -> MapDef {
    let mut m = Builder::new("Cutting Room", Theme::Foundry);
    m.fixed_pair(slab(-13.2, 4.8, 5.6, 5.0));
    m.fixed(slab(0.0, 2.0, 5.0, 0.6));
    m.fixed_pair(ledge(-14.4, 1.8, 3.2));
    m.fixed_pair(slab(-13.4, -1.4, 4.0, 0.45));
    m.fixed_pair(ledge(-7.4, 5.2, 2.8).moving(motion(0.0, -5.6, 6.5, 0.0)));
    m.fixed(ledge(-4.5, -4.3, 3.4).moving(motion(9.0, 0.0, 9.0, 0.0)));

    let saw = |x: f32, y: f32, radius: f32, motion: MotionDef| HazardDef {
        kind: HazardKind::Saw,
        shape: Shape::Ball { radius },
        pos: vec2(x, y),
        rot: 0.0,
        damage_per_second: 70.0,
        knockback: 17.0,
        motion: Some(MotionDef { spin: 9.0, ..motion }),
    };
    // Along the bottom, up and down beside the middle, and one over it.
    m.hazard_pair(saw(-9.0, 8.3, 1.2, motion(7.6, 0.0, 7.0, 0.0)));
    m.hazard_pair(saw(-4.1, -2.2, 0.65, motion(0.0, 5.6, 5.0, 0.25)));
    // Spikes under the outer ledges, against camping.
    m.hazard_pair(HazardDef {
        kind: HazardKind::Spikes,
        shape: Shape::rect(0.4, 1.8),
        pos: vec2(-15.8, 3.7),
        rot: 0.0,
        damage_per_second: 40.0,
        knockback: 12.0,
        motion: None,
    });

    m.prop_pair(crate_on(-11.6, 4.8, 1.1));
    m.prop_pair(crate_on(-14.4, -1.4, 0.95));
    m.prop(barrel_on(0.0, 2.0, PropKind::ExplosiveBarrel));
    m.prop_pair(barrel_on(-13.2, 4.8, PropKind::Barrel));

    m.spawn_pairs(&[(-1.6, 1.3), (-14.4, 4.1), (-14.6, 1.1), (-12.6, -2.1)]);
    m.finish()
}

/// Islands and swings with nothing at all underneath.
fn loose_moorings() -> MapDef {
    let mut m = Builder::new("Loose Moorings", Theme::Dusk);
    let island = |w: f32, h: f32| Shape::Poly {
        points: vec![vec2(-w, 0.0), vec2(w, 0.0), vec2(w * 0.55, h), vec2(-w * 0.5, h * 0.9)],
    };
    m.fixed(StaticDef::new(island(2.8, 1.7), vec2(0.0, 2.1)));
    m.fixed_pair(StaticDef::new(island(2.4, 1.5), vec2(-12.4, 3.6)));
    m.fixed(StaticDef::new(island(1.8, 1.0), vec2(0.0, -3.4)));

    // Swings on two ropes.
    for (x, i) in [-6.8, 6.8].into_iter().zip(m.prop_pair(plank(-6.8, 1.6, 4.2, 0.35))) {
        m.hang(i, vec2(-2.0, 0.0), vec2(x - 1.4, -9.0));
        m.hang(i, vec2(2.0, 0.0), vec2(x + 1.4, -9.0));
    }
    // Rocking platforms, pinned a little above their centre so that they right themselves.
    for i in m.prop_pair(plank(-11.6, -1.6, 4.0, 0.4).density(1.4)) {
        m.pin(i, vec2(0.0, -0.15), Some((-0.5, 0.5)), None);
    }
    // Last chance to catch yourself.
    for i in m.prop_pair(plank(-5.4, 6.4, 3.6, 0.4).density(1.4)) {
        m.pin(i, vec2(0.0, -0.15), Some((-0.5, 0.5)), None);
    }
    m.prop_pair(crate_on(-13.4, 3.6, 1.0));
    m.prop(crate_on(0.0, 2.1, 1.0));
    m.prop(barrel_on(0.0, -3.4, PropKind::ExplosiveBarrel));

    m.spawn_pairs(&[(-1.7, 1.4), (-11.4, 2.9), (-1.1, -4.1), (-6.8, 0.8), (-12.4, -2.4)]);
    m.finish()
}

/// Grass, two ledges, a table in the middle. Nothing here is out to get anybody.
fn picnic() -> MapDef {
    let mut m = Builder::new("Picnic", Theme::Meadow);
    m.fixed(slab(0.0, 5.4, 25.0, 3.6));
    m.fixed_pair(slab(-11.4, 4.5, 2.2, 1.4));
    m.fixed_pair(ledge(-7.2, 2.3, 4.4));
    m.fixed(ledge(0.0, -0.4, 5.6));

    // The table: a sturdy top on two blocks.
    m.fixed_pair(slab(-1.3, 4.3, 0.5, 1.3));
    m.prop(plank(0.0, 4.13, 4.4, 0.3).density(1.6));
    m.prop_pair(crate_on(-4.9, 5.4, 1.0));

    m.spawn_pairs(&[(-1.6, -1.1), (-6.2, 1.6), (-8.4, 1.6), (-3.4, 4.7), (-11.4, 3.8)]);
    m.finish()
}

/// Islands in the sky. Updrafts catch whoever falls between them, and the clouds do not hold for
/// long.
fn cloud_nine() -> MapDef {
    let mut m = Builder::new("Cloud Nine", Theme::Cloudtop);
    let island = |w: f32, h: f32| Shape::Poly {
        points: vec![vec2(-w, 0.0), vec2(w, 0.0), vec2(w * 0.6, h), vec2(-w * 0.6, h)],
    };
    m.fixed(StaticDef::new(island(3.0, 1.7), vec2(0.0, 1.7)));
    m.fixed_pair(StaticDef::new(island(3.1, 1.8), vec2(-11.6, 3.4)));
    let updraft = ZoneKind::Wind { push: vec2(0.0, -44.0), gust: 0.0 };
    m.zone_pair(updraft, (-8.4, -3.2), (-2.2, 9.0));

    let cloud = |x: f32, top: f32, w: f32| slab(x, top, w, 0.5).one_way().crumbling(0.7, 3.5);
    m.fixed_pair(cloud(-5.8, -3.4, 3.2));
    m.fixed_pair(ledge(-11.8, -0.2, 3.8));
    m.fixed(cloud(0.0, -1.6, 3.4));
    m.fixed(cloud(0.0, -5.8, 3.0));

    m.prop_pair(crate_on(-13.0, 3.4, 1.0));
    m.prop_pair(barrel_on(-9.6, 3.4, PropKind::Barrel));
    m.prop(barrel_on(0.0, 1.7, PropKind::ExplosiveBarrel));

    m.spawn_pairs(&[(-1.8, 1.0), (-10.9, 2.7), (-14.2, 2.7), (-12.9, -0.9), (-10.7, -0.9)]);
    m.finish()
}

/// Two luggage belts that feed each other through portals in the walls. Mind the suitcases.
fn lost_luggage() -> MapDef {
    let mut m = Builder::new("Lost Luggage", Theme::Neon);
    m.fixed_pair(StaticDef::block(-15.7, 0.0, 0.8, 18.0));
    m.fixed_pair(slab(-8.4, 6.6, 13.8, 2.6).belt(-3.2));
    m.fixed(slab(0.0, 5.8, 3.0, 3.4));
    m.fixed_pair(slab(-12.4, -1.8, 5.8, 0.6).belt(3.2));
    m.fixed(ledge(0.0, 2.0, 5.4));
    m.fixed_pair(ledge(-4.6, 3.6, 3.0));
    m.fixed(ledge(0.0, -2.8, 4.0));
    // In at the bottom, out at the top on the other side.
    let left = std::f32::consts::PI;
    m.portal(1.25, (-15.3, 5.3, 0.0), (15.3, -3.1, left));
    m.portal(1.25, (15.3, 5.3, left), (-15.3, -3.1, 0.0));

    for x in [-12.0, -8.5] {
        m.prop_pair(crate_on(x, 6.6, 1.0));
    }
    m.prop_pair(crate_on(-11.2, -1.8, 0.9));
    m.prop_pair(barrel_on(-4.4, 6.6, PropKind::Barrel));
    m.prop(barrel_on(0.0, 5.8, PropKind::ExplosiveBarrel));

    m.spawn_pairs(&[(-1.5, 1.3), (-5.4, 2.9), (-3.8, 2.9), (-1.1, -3.5)]);
    m.finish()
}

/// A plain jetty. Falling off means a swim, not the end.
fn the_pier() -> MapDef {
    let mut m = Builder::new("The Pier", Theme::Lagoon);
    m.fixed(slab(0.0, 8.4, 32.0, 1.6));
    m.fixed(slab(0.0, 4.2, 19.0, 0.6));
    for x in [-8.0_f32, -2.8, 2.8, 8.0] {
        m.fixed(slab(x, 4.8, 0.6, 3.6));
    }
    m.fixed_pair(ledge(-11.4, 5.5, 2.4));
    m.fixed_pair(ledge(-6.2, 1.2, 4.0));
    m.fixed(ledge(0.0, -1.5, 5.0));
    m.zone(ZoneKind::Water, (-17.5, 17.5), (6.0, 10.0));

    m.prop_pair(crate_on(-4.4, 4.2, 1.0));
    m.prop_pair(crate_on(-13.4, 6.4, 1.0));

    m.spawn_pairs(&[(-1.5, -2.2), (-5.2, 0.5), (-7.3, 0.5), (-1.6, 3.5), (-8.2, 3.5)]);
    m.finish()
}

/// Two shafts in which gravity points the other way.
fn topsy_turvy() -> MapDef {
    let mut m = Builder::new("Topsy Turvy", Theme::Orbit);
    m.fixed(slab(0.0, 6.0, 23.0, 3.0));
    // Ceilings to stand on, from below.
    m.fixed_pair(slab(-7.8, -5.8, 7.4, 1.0));
    m.zone_pair(ZoneKind::Gravity { scale: -1.0 }, (-10.4, -5.2), (-5.4, 7.5));
    m.fixed(slab(0.0, 1.6, 4.6, 0.6));
    m.fixed_pair(slab(-13.8, 1.2, 3.8, 0.6));
    m.fixed(ledge(0.0, -2.2, 3.6));
    // Fences between here and there.
    m.fixed_pair(slab(-7.8, 0.2, 2.2, 0.5));

    m.prop_pair(
        PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), vec2(-8.6, -4.28))
            .density(0.7)
            .hp(110.0),
    );
    m.prop(barrel_on(0.0, 1.6, PropKind::ExplosiveBarrel));
    m.prop_pair(crate_on(-3.4, 6.0, 1.0));
    m.prop_pair(crate_on(-14.6, 1.2, 1.0));

    m.spawn_pairs(&[(-1.5, 0.9), (-2.0, 5.3), (-13.0, 0.5), (-6.6, -4.2), (-1.2, -2.9)]);
    m.finish()
}

/// A harbour basin with things adrift in it, some of which go off.
fn low_tide() -> MapDef {
    let mut m = Builder::new("Low Tide", Theme::Lagoon);
    m.fixed(slab(0.0, 8.2, 32.0, 1.8));
    let shore = vec![vec2(-3.2, -2.7), vec2(2.4, -2.7), vec2(3.4, 2.7), vec2(-3.2, 2.7)];
    m.fixed_pair(StaticDef::new(Shape::Poly { points: shore }, vec2(-13.0, 5.8)));
    let rock = vec![vec2(-1.9, -3.2), vec2(1.9, -3.2), vec2(3.0, 3.2), vec2(-3.0, 3.2)];
    m.fixed(StaticDef::new(Shape::Poly { points: rock }, vec2(0.0, 5.2)));
    m.zone(ZoneKind::Water, (-10.8, 10.8), (4.0, 10.0));
    m.fixed_pair(ledge(-6.4, 0.4, 3.4));
    m.fixed_pair(ledge(-13.0, -0.6, 3.6));
    m.fixed(ledge(0.0, -1.6, 4.0));
    m.fixed_pair(ledge(-7.6, -3.8, 3.0).moving(motion(3.4, 0.0, 9.0, 0.0)));

    // Rafts and flotsam.
    m.prop_pair(plank(-6.4, 3.9, 3.4, 0.45).density(0.8));
    m.prop_pair(barrel_on(-6.4, 3.66, PropKind::Barrel));
    m.prop_pair(barrel_on(-3.9, 4.6, PropKind::ExplosiveBarrel));
    m.prop_pair(crate_on(-9.4, 4.4, 1.0));
    m.prop_pair(crate_on(-14.4, 3.1, 1.0));

    m.spawn_pairs(&[(-1.2, 1.3), (-12.4, 2.4), (-5.4, -0.3), (-13.4, -1.3), (-1.2, -2.3)]);
    m.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_are_well_formed() {
        let maps = all();
        assert_eq!(maps.len(), 22);
        for map in maps {
            let name = &map.name;
            assert_eq!(validate_fully(&map), Ok(()), "{name}");
            assert!(map.spawns.len() >= crate::MAX_PLAYERS, "{name}");
            assert!(map.spawns.iter().all(|&p| !map.is_out(p)), "{name}");
            for (i, a) in map.spawns.iter().enumerate() {
                let near = map.spawns[..i].iter().find(|b| b.distance(*a) < 1.1);
                assert!(near.is_none(), "{name}: spawns {a:?} and {near:?} are too close");
            }
            for j in &map.joints {
                for body in [j.a, j.b] {
                    if let BodyRef::Prop(i) = body {
                        assert!((i as usize) < map.props.len(), "{name}");
                    }
                }
            }
            let mut shapes: Vec<&Shape> = map.statics.iter().map(|s| &s.shape).collect();
            shapes.extend(map.props.iter().map(|p| &p.shape));
            shapes.extend(map.hazards.iter().map(|h| &h.shape));
            assert!(shapes.iter().all(|s| crate::sim::collider(s).is_some()), "{name}");
        }
    }
}
