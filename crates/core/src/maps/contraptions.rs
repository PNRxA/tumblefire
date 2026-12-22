//! Maps around machines: cannons, lasers, magnets, buttons and blocks that break; and two quiet
//! ones to recover on.

use super::build::*;
use crate::math::vec2;
use crate::protocol::*;
use std::f32::consts::FRAC_PI_2;

const UP: f32 = -FRAC_PI_2;

fn ball(x: f32, floor: f32, radius: f32) -> PropDef {
    PropDef::new(PropKind::Boulder, Shape::Ball { radius }, vec2(x, floor - radius))
        .density(0.35)
        .material(Material::Rubber)
}

/// Whoever misses the ring lands in a cannon, and is back in the show.
pub fn big_top() -> MapDef {
    let mut m = Builder::new("Big Top", Theme::Carnival);
    m.fixed(slab(0.0, 6.4, 12.4, 3.2));
    m.fixed_pair(slab(-13.2, 5.2, 5.6, 4.4));
    m.fixed_pair(ledge(-4.6, 2.9, 3.2));
    m.fixed(ledge(0.0, -0.3, 5.0));
    m.fixed_pair(ledge(-12.2, 1.4, 3.6));
    m.fixed_pair(ledge(-7.4, -2.6, 3.4));
    m.cannon_pair(-8.3, 7.2, UP + 0.3, 0.3, 24.0, 1.8);
    m.pad_pair(-14.6, 5.2, 1.8, 0.0, vec2(4.0, -19.0));
    m.prop(ball(-1.4, 6.4, 0.75));
    m.prop(ball(1.4, 6.4, 0.75));
    m.prop_pair(crate_on(-11.2, 5.2, 1.0));
    m.prop_pair(barrel_on(-5.0, 6.4, PropKind::Barrel));
    m.prop(barrel_on(0.0, -0.3, PropKind::ExplosiveBarrel));
    m.spawn_pairs(&[(-3.4, 5.7), (-12.8, 4.5), (-12.2, 0.7), (-1.6, -1.0), (-7.4, -3.3)]);
    m.finish()
}

/// Walls of chocolate between everybody, for as long as they last.
pub fn sugar_rush() -> MapDef {
    let mut m = Builder::new("Sugar Rush", Theme::Candy);
    m.fixed(slab(0.0, 6.8, 26.0, 2.6));
    let chocolate = |x: f32, top: f32, w: f32, h: f32| slab(x, top, w, h).brick(70.0, 9.0);
    for top in [3.2, 4.4, 5.6] {
        m.fixed_pair(chocolate(-4.2, top, 1.3, 1.2));
        m.fixed_pair(chocolate(-9.6, top, 1.3, 1.2));
    }
    // A bar of it in the air, with a solid middle.
    m.fixed(slab(0.0, 1.3, 2.4, 0.6));
    for x in [-1.9, -3.3, -4.7] {
        m.fixed_pair(chocolate(x, 1.3, 1.4, 0.6));
    }
    m.fixed_pair(slab(-10.4, 0.6, 5.4, 0.5).belt(3.0));
    m.fixed_pair(ledge(-6.4, -2.9, 3.6));
    let drop = StaticDef::new(Shape::Ball { radius: 0.7 }, vec2(-14.6, 3.6));
    m.fixed_pair(drop.surface(Surface::Rubber));
    m.fixed(slab(0.0, -5.0, 3.0, 0.5));
    m.prop_pair(crate_on(-6.6, 6.8, 1.1));
    m.prop_pair(crate_on(-6.4, -2.9, 0.9));
    m.prop_pair(barrel_on(-12.0, 6.8, PropKind::ExplosiveBarrel));
    m.spawn_pairs(&[(-1.5, 6.1), (-7.6, 6.1), (-11.0, 6.1), (-9.6, -0.1), (-0.6, 0.6)]);
    m.finish()
}

/// Up a cave on mushrooms, with little weight in the middle of it.
pub fn spore_score() -> MapDef {
    let mut m = Builder::new("Spore Score", Theme::Fungus);
    m.map_size(12.0, 12.0);
    m.fixed(slab(0.0, 10.2, 15.0, 3.0));
    m.fixed_pair(StaticDef::block(-11.6, 3.0, 0.8, 9.0));
    m.fixed_pair(ledge(-6.4, 7.0, 3.6));
    m.fixed(ledge(0.0, 4.6, 4.6));
    m.fixed_pair(ledge(-8.4, 3.2, 3.4));
    m.fixed_pair(ledge(-4.4, 0.6, 2.8));
    m.fixed(slab(0.0, 1.6, 2.2, 0.5));
    m.fixed_pair(ledge(-8.6, -2.6, 3.4));
    m.fixed(ledge(0.0, -3.4, 4.4));
    m.fixed_pair(slab(-5.2, -6.6, 3.0, 0.5));
    m.zone(ZoneKind::Gravity { scale: 0.45 }, (-2.6, 2.6), (-9.5, 9.5));
    m.magnet(0.0, -7.4, 4.0, 24.0, 5.0, 0.0);
    m.pad_pair(-6.2, 10.2, 1.8, 0.0, vec2(-1.5, -21.0));
    m.prop_pair(crate_on(-3.4, 10.2, 1.0));
    m.prop(crate_on(0.0, 4.6, 0.9));
    m.prop_pair(barrel_on(-8.8, 3.2, PropKind::Barrel));
    m.spawn_pairs(&[
        (-4.6, 9.5),
        (-6.4, 6.3),
        (-8.0, 2.5),
        (-8.6, -3.3),
        (-0.6, 0.9),
        (-4.6, -0.1),
    ]);
    m.finish()
}

/// Two forts of building blocks and nothing that moves by itself.
pub fn toy_soldiers() -> MapDef {
    let mut m = Builder::new("Toy Soldiers", Theme::Playroom);
    m.fixed(slab(0.0, 6.4, 27.0, 3.0));
    m.fixed_pair(slab(-10.6, 4.4, 5.0, 2.0));
    m.fixed_pair(slab(-12.0, 2.4, 2.2, 2.0));
    m.fixed_pair(slab(-6.0, 5.2, 1.6, 1.2));
    m.fixed_pair(ledge(-7.6, 1.4, 3.4));
    m.fixed_pair(ledge(-3.6, 2.8, 2.6));
    m.fixed(slab(0.0, 0.8, 4.0, 0.6));
    m.prop_pair(crate_on(-9.4, 4.4, 1.0));
    m.prop(crate_on(0.0, 6.4, 1.2));
    m.spawn_pairs(&[(-1.7, 5.7), (-12.0, 1.7), (-7.6, 0.7), (-10.8, 3.7), (-1.2, 0.1)]);
    m.finish()
}

/// Lasers take turns, and somebody left the machines on.
pub fn night_shift() -> MapDef {
    let mut m = Builder::new("Night Shift", Theme::Foundry);
    m.fixed(slab(0.0, 6.6, 25.0, 2.8));
    m.fixed_pair(slab(-12.6, 2.6, 4.6, 0.6));
    m.fixed_pair(slab(-6.2, 3.4, 3.4, 0.5));
    m.fixed(slab(0.0, 0.9, 5.4, 0.6));
    m.fixed_pair(slab(-8.0, -1.4, 4.2, 0.5).belt(-2.5));
    m.fixed(ledge(0.0, -3.8, 4.0));
    // One side, then the other; the way across the top, then the way across the middle.
    m.beam((-9.6, 6.6), (-9.6, -0.9), 1.4, 3.6, 0.0);
    m.beam((9.6, 6.6), (9.6, -0.9), 1.4, 3.6, 0.5);
    m.beam((-3.9, 6.6), (-3.9, -6.5), 1.2, 3.8, 0.25);
    m.beam((3.9, 6.6), (3.9, -6.5), 1.2, 3.8, 0.75);
    m.prop_pair(crate_on(-12.8, 2.6, 1.0));
    m.prop_pair(barrel_on(-6.2, 3.4, PropKind::ExplosiveBarrel));
    m.prop(barrel_on(0.0, 6.6, PropKind::Barrel));
    m.prop_pair(crate_on(-7.4, 6.6, 1.1));
    m.spawn_pairs(&[(-1.6, 5.9), (-11.4, 5.9), (-11.2, 1.9), (-1.6, 0.2), (-1.2, -4.5)]);
    m.finish()
}

/// Nothing but sky, two rocks, and two magnets that cannot agree.
pub fn polar_opposites() -> MapDef {
    let mut m = Builder::new("Polar Opposites", Theme::Orbit);
    m.fixed(slab(0.0, 5.6, 18.0, 1.4));
    m.fixed_pair(slab(-13.0, 3.6, 3.0, 0.7));
    m.fixed(ledge(0.0, 1.8, 3.6));
    m.magnet(-6.6, -0.6, 5.0, 34.0, 4.0, 0.0);
    m.magnet(6.6, -0.6, 5.0, 34.0, 4.0, 0.5);
    let ball = |x: f32| {
        PropDef::new(PropKind::Boulder, Shape::Ball { radius: 0.55 }, vec2(x, 5.05))
            .density(0.6)
            .material(Material::Metal)
    };
    m.prop_pair(ball(-6.6));
    m.prop_pair(barrel_on(-4.4, 5.6, PropKind::Barrel));
    m.prop_pair(crate_on(-13.2, 3.6, 0.9));
    m.spawn_pairs(&[(-1.0, 4.9), (-3.2, 4.9), (-8.0, 4.9), (-12.0, 2.9), (-0.9, 1.1)]);
    m.finish()
}

/// Every button opens something under somebody else.
pub fn pressing_matters() -> MapDef {
    let mut m = Builder::new("Pressing Matters", Theme::Playroom);
    m.fixed_pair(slab(-11.0, 6.2, 7.4, 3.2));
    m.fixed(slab(0.0, 6.2, 5.0, 3.2));
    // Trapdoors over the pits on both sides of the middle.
    let left = m.fixed(slab(-4.9, 6.2, 4.7, 0.5));
    let right = m.fixed(slab(4.9, 6.2, 4.7, 0.5));
    // Lifts at the ends.
    let lift_left = m.fixed(slab(-14.2, 5.9, 2.0, 0.3));
    let lift_right = m.fixed(slab(14.2, 5.9, 2.0, 0.3));
    m.fixed_pair(slab(-10.8, 0.6, 4.2, 0.5));
    m.fixed_pair(ledge(-5.4, 2.6, 3.2));
    m.fixed(slab(0.0, 1.4, 4.4, 0.6));
    m.fixed(ledge(0.0, -2.4, 3.4));
    // The ones up high are for trapdoors, across the arena; the ones below for lifts.
    m.plate(-10.8, 0.6, 1.2, 0.5, &[(right, 4.6, 0.7)]);
    m.plate(10.8, 0.6, 1.2, 0.5, &[(left, -4.6, 0.7)]);
    m.plate(-12.0, 6.2, 1.6, 1.2, &[(lift_left, 0.0, -5.9)]);
    m.plate(12.0, 6.2, 1.6, 1.2, &[(lift_right, 0.0, -5.9)]);
    m.prop_pair(crate_on(-9.6, 6.2, 1.1));
    m.prop(crate_on(0.0, 1.4, 1.0));
    m.prop(barrel_on(0.0, 6.2, PropKind::ExplosiveBarrel));
    m.spawn_pairs(&[(-1.6, 5.5), (-8.2, 5.5), (-9.4, -0.1), (-5.4, 1.9), (-1.6, 0.7)]);
    m.finish()
}

/// Two cups, one table. Good manners are optional.
pub fn tea_for_two() -> MapDef {
    let mut m = Builder::new("Tea for Two", Theme::Candy);
    m.fixed(slab(0.0, 5.6, 22.0, 1.2));
    m.fixed_pair(slab(-9.6, 3.9, 2.8, 1.7));
    m.fixed_pair(ledge(-5.0, 2.2, 3.6));
    m.fixed_pair(ledge(-10.6, 0.2, 3.0));
    m.fixed(slab(0.0, -0.4, 5.0, 0.6));
    m.fixed_pair(slab(-14.4, 5.0, 2.4, 0.6));
    m.prop_pair(crate_on(-3.0, 5.6, 1.0));
    m.prop_pair(
        PropDef::new(PropKind::Barrel, Shape::rect(0.8, 1.05), vec2(-5.4, 1.67))
            .density(0.5)
            .hp(90.0)
            .material(Material::Glass),
    );
    m.spawn_pairs(&[(-1.4, 4.9), (-6.6, 4.9), (-9.6, 3.2), (-10.6, -0.5), (-1.6, -1.1)]);
    m.finish()
}
