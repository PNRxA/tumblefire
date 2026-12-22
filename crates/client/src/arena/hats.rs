//! Everything blobs wear on their heads. Units are blob radii; a hat sits on the origin, a little
//! below the top of the blob, and may be up to about 1.1 tall and 0.95 wide to either side.
//!
//! None of them is new: every hat has been sat on, shot at, mended or found. They share the
//! outline and the rim of the sticker with the blob below (see [`Worn`]), and keep to dull colours,
//! so that it is the blob one sees first.

use super::brush::*;
use super::stencil::Stencil;
use godot::builtin::Color;
use std::rc::Rc;
use tumblefire_core::protocol::look::HATS;

/// By number. The first nine are from before there were names.
pub const NAMES: [&str; HATS as usize] = [
    "No hat",
    "Party's over",
    "Bent crown",
    "Top hat",
    "Propeller cap",
    "Horns",
    "Halo on a wire",
    "Antennae",
    "Pot plant",
    "Ball cap",
    "Beanie",
    "Cowboy hat",
    "Wizard hat",
    "Tricorne",
    "Chef's hat",
    "Viking helmet",
    "Bowler",
    "Headphones",
    "Fried egg",
    "Pancakes",
    "Traffic cone",
    "Tough duck",
    "Saucepan",
    "Bucket",
    "Mortarboard",
    "Hard hat",
    "Wilted wreath",
    "Bunny ears",
    "Cat ears",
    "Shark fin",
    "Rain cloud",
    "Fez",
    "Sombrero",
    "Stolen cake",
    "Jester",
    "Yesterday's news",
];

/// The colours of hats, by letter: capitals are the shade of the small one.
fn dye(letter: u8) -> Color {
    rgb(match letter {
        b'k' => 0x141214,
        b'w' => 0xf1e9d6,
        b'W' => 0xc4bba6,
        b'c' => 0xdccaa2,
        b'C' => 0xa28d63,
        b'y' => 0xe5ac22,
        b'Y' => 0xa3700f,
        b'r' => 0xc23a30,
        b'R' => 0x842320,
        b'o' => 0xe06a28,
        b'O' => 0x9c4114,
        b'b' => 0x4384a6,
        b'B' => 0x295670,
        b'q' => 0x3d8580,
        b'Q' => 0x255450,
        b'g' => 0x6a9140,
        b'G' => 0x3e5f28,
        b'v' => 0x6d5b98,
        b'V' => 0x44386a,
        b'p' => 0xd4658f,
        b'P' => 0x95395f,
        b'n' => 0xa2754c,
        b'N' => 0x67432a,
        b'u' => 0xb4603c,
        b'U' => 0x793821,
        b's' => 0x9f9d99,
        b'S' => 0x64615e,
        b't' => 0xdad5c9,
        b'f' => 0x47434a,
        b'F' => 0x6b656e,
        _ => 0xff00ff,
    })
}

/// A piece of a hat, and how it has moved.
struct Piece(Rc<Stencil>, Xf);

/// A hat on a head, `xf` mapping its units, of `r` pixels each.
pub struct Worn {
    pieces: Vec<Piece>,
    r: f32,
}

/// `lean`: how far the wind (or haste) bends things. `speed` in pixels per second, `t` in seconds.
pub fn wear(hat: u8, xf: Xf, r: f32, lean: f32, speed: f32, t: f32) -> Worn {
    let still = |art| Piece(Stencil::of(art), xf);
    let turned =
        |art, x: f32, y: f32, a: f32| Piece(Stencil::of(art), xf.shift(v2(x, y)).rotate(a));
    let pieces = match hat {
        4 => {
            let spin = (t * (10.0 + speed * 0.03)).sin();
            let blades = xf.shift(v2(0.0, -0.63)).scale(if spin < 0.0 { -1.0 } else { 1.0 }, 1.0);
            let blades = blades.scale(spin.abs().max(0.12), 1.0);
            vec![still(PROPELLER_CAP), Piece(Stencil::of(PROPELLER), blades)]
        }
        6 => {
            let bob = xf.shift(v2(-lean * 0.2, 0.03 * (t * 3.0).sin()));
            vec![still(HALO_WIRE), Piece(Stencil::of(HALO), bob)]
        }
        7 => [-1.0f32, 1.0]
            .map(|s| {
                let a = s * 0.42 + 0.07 * (t * 6.0 + s).sin() - lean * 0.5;
                turned(if s < 0.0 { ANTENNA } else { ANTENNA_BENT }, s * 0.2, 0.1, a)
            })
            .into(),
        10 => vec![still(BEANIE), turned(POMPOM, -lean * 0.3, -0.76, lean)],
        24 => {
            let swing = 0.12 * (t * 3.0).sin() - lean * 0.6;
            vec![still(MORTARBOARD), turned(TASSEL, 0.62, -0.3, swing)]
        }
        26 => {
            let mut all = vec![still(WREATH)];
            for (x, y, k, a, art) in [
                (-0.62, 0.06, 0.8, -0.5, ROSE),
                (0.62, 0.06, 0.8, 0.5, DAISY),
                (-0.32, -0.08, 0.9, -0.2, DAISY),
                (0.33, -0.08, 0.9, 0.3, ROSE),
                (0.0, -0.13, 1.1, 0.05, ROSE),
            ] {
                all.push(Piece(Stencil::of(art), xf.shift(v2(x, y)).rotate(a).scale(k, k)));
            }
            all
        }
        27 => vec![
            still(BUNNY_BAND),
            turned(BUNNY_EAR, -0.26, 0.05, -0.12 - lean * 0.5),
            turned(BUNNY_FLOP, 0.26, 0.05, 0.1 - lean * 0.3),
        ],
        30 => {
            let y = -0.62 + 0.03 * (t * 1.7).sin();
            let cloud = xf.shift(v2(-lean * 0.4, y));
            let mut all = vec![];
            for (i, x) in [-0.38, 0.3, -0.12, 0.44].into_iter().enumerate() {
                let fall = (t * 1.5 + i as f32 * 0.29).fract();
                let drop = cloud.shift(v2(x, 0.2 + fall * 0.42)).scale(1.0, 1.0 - fall * 0.6);
                all.push(Piece(Stencil::of(RAINDROP), drop));
            }
            if (t * 0.7).fract() < 0.62 {
                all.push(Piece(Stencil::of(BOLT), cloud));
            }
            all.push(Piece(Stencil::of(CLOUD), cloud));
            all
        }
        31 => {
            vec![still(FEZ), turned(TASSEL, 0.36, -0.56, 0.1 - lean * 0.6 + 0.08 * (t * 3.0).sin())]
        }
        33 => {
            let mut all = vec![still(CAKE)];
            for (i, x) in [-0.26, 0.24].into_iter().enumerate() {
                let sway = 0.12 * (t * 11.0 + i as f32 * 2.0).sin() - lean * 0.6;
                all.push(turned(CANDLE_FLAME, x, -0.68, sway));
            }
            all
        }
        34 => {
            let sway = 0.05 * (t * 4.0).sin() - lean * 0.3;
            vec![
                turned(JESTER_TOP, 0.0, -0.2, sway),
                turned(JESTER_LEFT, -0.2, 0.0, sway * 0.7),
                turned(JESTER_RIGHT, 0.2, 0.0, sway),
                still(JESTER_BAND),
            ]
        }
        n => STILL.iter().filter(|s| s.0 == n).map(|s| still(s.1)).collect(),
    };
    Worn { pieces, r }
}

impl Worn {
    /// Its silhouette, `grow` radii larger: for the outlines that it shares with the blob.
    pub fn hull(&self, b: &mut Brush, grow: f32, color: Color) {
        for Piece(art, xf) in &self.pieces {
            b.hull(art, xf, self.r, grow, color);
        }
    }
    pub fn paint(&self, b: &mut Brush) {
        for Piece(art, xf) in &self.pieces {
            b.stamp(art, xf, self.r, dye);
        }
    }
}

// ---------------------------------------------------------------- the pictures

/// Hats without moving parts.
const STILL: &[(u8, &str)] = &[
    // A party cone, crumpled, with tape on it
    (
        1,
        "Sw,6 2 -94 -20 -110; Sw,6 2 -94 4 -120; Sw,6 2 -94 24 -106;
         Pp,3 -44 12 -30 -34 -34 -46 -8 -98 12 -96 24 -52 44 10; d_,9;
         py -36 -12 31 -30 36 -14 -40 4; py -26 -60 21 -72 26 -56 -31 -44;
         sk,3 -30 -38 -12 -30 -4 -36; Pt -4 -46 20 -30 14 -20 -10 -36",
    ),
    // A crown that somebody sat on
    (
        2,
        "Py,2 -50 14 -60 -34 -32 -16 -10 -58 14 -18 34 -26 58 -46 50 14; d_,9;
         pY -50 14 -52 1 51 1 50 14; Oy -61 -39 7 7; Oy -11 -63 8 8;
         Or -26 7 7 7; Ob 0 7 7 7; ok 26 7 6 6; ow -29 4 2 2; sw,4 -44 -16 -46 -4; sk,3 20 -22 14 -8 20 -2",
    ),
    // A stovepipe with an open lid
    (
        3,
        "Pf,2 -38 -78 34 -110 40 -100 -30 -70; Pf,3 -36 8 -40 -34 -34 -46 -42 -78 38 -78 36 8; d_,9;
         ok -2 -77 37 5; pr -37 0 -39 -24 37 -24 36 0; pR 20 0 20 -24 37 -24 36 0;
         Pn,2 6 -64 26 -66 28 -44 8 -42; sw,3 2 -58 10 -56; sw,3 24 -50 32 -48; sF,5 -32 -70 -29 -52;
         Pf,6 -68 -2 -50 2 50 2 68 -2 66 14 -66 14; sF,4 -52 6 -20 7",
    ),
    // Horns, one of them broken off and one mended
    (
        5,
        "Pc,5 28 16 42 -12 66 -24 82 -58 92 -26 82 6 58 28; d_,8; cC,5 44 -4 56 4 64 18; cC,5 58 -16 70 -8 78 4;
         Pc,3 -28 16 -42 -12 -60 -22 -66 -30 -72 -20 -80 -24 -86 -6 -80 8 -58 28; d_,8;
         cC,5 -44 -4 -56 4 -64 18; Pt -52 -24 -40 -28 -62 22 -74 18",
    ),
    // A plant that could do with water
    (
        8,
        "Gg 0 -30 -8 -54 -36 -78 -56 -76 -44 -54 -22 -36; d_,8; cG,3 -4 -34 -24 -58 -48 -72;
         Gg 2 -30 2 -60 16 -88 30 -98 30 -70 16 -44; d_,8; cG,3 6 -36 14 -64 27 -90;
         Gn 8 -34 30 -48 54 -40 62 -16 46 -28 28 -30; cN,3 14 -35 36 -40 56 -26;
         Pu,2 -32 -28 32 -28 24 14 -24 14; d_,8; Pu,3 -39 -40 39 -40 37 -23 -37 -23; sU,4 -32 -26 32 -26;
         sk,3 -10 -22 -4 -12 -12 -4 -6 6",
    ),
    // A ball cap worn sideways, with a bite out of its peak
    (
        9,
        "PR,5 20 -2 62 2 80 8 78 14 88 13 98 16 96 26 60 22 20 22;
         Pr,12 -56 16 -55 -14 -38 -40 0 -52 38 -40 55 -14 56 16; d_,9;
         pw,6 -22 16 -20 -24 -8 -50 8 -50 20 -24 22 16; sk,6 -9 -26 9 -6; sk,6 9 -26 -9 -6;
         OR 0 -53 9 5; sk,3 -40 -24 -34 -14; sk,3 -46 -14 -34 -24; sR,4 -54 8 -26 8",
    ),
    // For the kind of west that has holes in it
    (
        11,
        "Pn,10 -42 10 -38 -48 -26 -66 0 -52 24 -68 38 -48 42 10; d_,9; pN -41 4 -40 -14 40 -14 41 4;
         sN,5 0 -46 0 -22; Ok 17 -34 6 6; sk,3 17 -34 28 -42; sk,3 17 -34 27 -26; sk,3 17 -34 8 -42;
         Pn,8 -102 -30 -84 -20 -46 2 46 2 84 -20 102 -30 88 0 72 8 64 4 56 20 -58 20 -84 0;
         cN,4 -84 -10 -52 12 0 12 44 12; Ty 0 -4 14 7",
    ),
    // Whatever it cast last, it hit the hat
    (
        12,
        "Pv,5 -46 10 -32 -34 -24 -54 -8 -80 20 -102 58 -94 38 -80 26 -66 32 -40 46 10; d_,9;
         cV,5 -26 -46 -8 -52 6 -42; cV,5 26 -66 14 -70 4 -62; ty -12 -24 14 6 10; ty 18 -28 9 4 -20; ty 12 -80 7 3;
         Pq,2 -34 -16 -24 -20 -20 -4 -38 0; ok 47 -92 5 4 20; sn,4 42 -92 50 -86;
         PV,7 -84 4 -50 0 50 0 84 4 82 16 -82 16; sv,4 -60 6 -10 5",
    ),
    // A tricorne with a history
    (
        13,
        "Pf,5 -98 -14 -62 -28 -40 -48 0 -66 40 -48 62 -28 98 -14 54 22 34 20 28 10 20 21 -54 22; d_,10;
         sy,6 -86 -8 -46 11 -4 7; sy,6 10 6 46 11 86 -8;
         ow 0 -28 15 14; pw,3 -9 -20 9 -20 7 -5 -7 -5; ok -6 -28 4 5; ok 6 -28 4 5; sk,2 -2 -11 -2 -5; sk,2 3 -11 3 -5;
         sF,4 -36 -40 -16 -54; Pn,2 -58 -18 -44 -24 -38 -10 -52 -5",
    ),
    // The special was tomato
    (
        14,
        "Gw -40 -2 -56 -26 -56 -56 -30 -70 -6 -88 24 -80 52 -68 60 -38 42 -2; d_,10;
         cW,4 -20 -8 -22 -30 -30 -44; cW,4 4 -8 4 -36 10 -50; cW,4 24 -8 28 -28 38 -38;
         gr 6 -66 22 -74 36 -64 42 -48 38 -34 33 -46 26 -50 22 -28 16 -50 8 -54; or 48 -26 4 5;
         Pw,3 -46 -8 46 -8 45 18 -45 18; sW,4 -38 12 38 12; or -30 2 4 3",
    ),
    // Raided once too often
    (
        15,
        "Pc,5 42 0 62 -18 74 -66 96 -20 80 10 46 20; d_,8; cC,5 58 -8 68 0 72 10; cC,5 70 -30 80 -24 86 -14;
         Pc,3 -42 0 -60 -16 -66 -30 -74 -26 -82 -36 -92 -10 -76 12 -46 20; d_,8; cC,5 -58 -8 -68 0 -72 10;
         Ps,14 -54 12 -53 -14 -36 -42 0 -54 36 -42 53 -14 54 12; d_,9; pS,2 -8 12 -8 -52 8 -52 8 12;
         cS,5 -42 -22 -30 -18 -22 -30; ct,4 -34 -34 -26 -40; Ps,4 -60 0 60 0 60 18 -60 18;
         ok -40 9 5 5; ok 0 9 5 5; ot 40 9 5 5; pU 20 0 34 0 30 18 14 18",
    ),
    // A bowler with a ticket in its band
    (
        16,
        "Pf,16 -45 8 -46 -24 -30 -50 -4 -48 14 -56 36 -42 46 -20 45 8; d_,9; Pw,1 20 -36 40 -42 44 -18 24 -12;
         sk,3 27 -30 36 -33; sk,3 28 -23 36 -25; pR -45 0 -46 -18 46 -18 45 0; cF,5 -34 -30 -28 -42 -16 -44;
         Pf,7 -72 -4 -50 3 50 3 72 -4 66 14 -66 14; sF,4 -50 8 -16 9",
    ),
    // Headphones: around the head, down to the ears, and held together by tape
    (
        17,
        "Af,13 0 72 98 102 180 360; aF,4 0 72 98 105 215 290; Pt 20 -40 44 -34 40 -12 16 -18; sW,3 22 -30 40 -26;
         Or 101 76 17 30; oR 105 78 10 20; Or -101 76 17 30; oR -97 78 10 20; ow -107 62 3 6;
         Ck,4 108 104 124 120 108 134",
    ),
    // Somebody's breakfast
    (
        18,
        "Gw -74 6 -56 -14 -26 -12 2 -20 38 -16 72 0 66 16 56 18 52 42 42 20 14 26 -14 20 -26 24 -32 40 -42 22 -62 20;
         d_,11; cn,5 -70 8 -54 -8 -30 -8; cn,5 50 -10 66 2 60 14; Oy 0 -8 28 20; oY 5 -2 20 12; oy 0 -9 24 14;
         ow -10 -15 8 4 -20; ok 34 0 2 2; ok 40 8 2 2; ok -42 6 2 2; ok -34 12 2 2; ok 22 14 2 2",
    ),
    // A stack, half eaten
    (
        19,
        "Pn,9 -58 0 56 -2 58 16 -56 18; Pc,9 -62 -18 54 -20 56 -2 -60 0; pn,6 -56 -8 50 -9 50 -3 -56 -1;
         Pn,9 -52 -36 58 -36 58 -18 -52 -18; Pc,8 -58 -54 20 -56 26 -48 34 -50 38 -40 48 -36 -56 -36;
         gN -48 -52 -20 -58 14 -56 24 -46 20 -26 14 -42 4 -42 0 -12 -8 -14 -10 -40 -34 -42 -36 -22 -42 -24 -44 -42;
         Py,3 -22 -72 4 -74 6 -58 -20 -56; pY 0 -73 4 -74 6 -58 1 -58",
    ),
    // Borrowed from a road that needed it
    (
        20,
        "Po,3 -38 4 -26 -32 -30 -44 -10 -98 10 -98 38 4; d_,9;
         pw -30 -20 -26 -32 -28 -40 23 -44 30 -20; pw -20 -72 -14 -88 13 -88 18 -72; d_,8;
         sk,4 -30 -8 -6 -36; sk,4 -16 -4 6 -30; sk,3 22 -58 14 -50 22 -42;
         PO,3 -58 0 58 0 56 16 -60 16; so,4 -46 6 -10 6",
    ),
    // This duck has seen baths you would not believe
    (
        21,
        "Gy -40 -28 -62 -48 -78 -44 -70 -14 -46 12 0 20 36 12 46 -10 30 -28 -8 -26; d_,10;
         cY,5 -40 -14 -24 -4 -6 -10; cY,5 -34 -4 -20 4 -4 0; Po,3 42 -66 76 -58 74 -50 46 -44; sO,3 48 -55 72 -54;
         Oy 22 -54 28 27; d_,9; sk,5 -2 -66 48 -50; pk,3 20 -66 40 -58 36 -42 22 -46;
         sk,5 6 -52 14 -46; sk,3 -4 -76 6 -70; sk,3 -4 -70 6 -76",
    ),
    // Dented, never washed up
    (
        22,
        "Sf,11 42 -40 102 -56; sF,4 52 -45 92 -55; ok 98 -55 3 3;
         Ps,5 -52 10 -48 -20 -42 -28 -49 -50 49 -50 52 10; d_,9; pt,2 -40 -44 -30 -44 -32 -32 -36 -30; pS -50 -8 -48 -20 -46 -24 -20 -4;
         gf 6 -50 34 -50 40 -34 32 -24 24 -34 16 -30 10 -40; Ps,4 -58 4 58 4 58 16 -58 16; sS,4 -40 11 50 11",
    ),
    // The paint in it was still wet
    (
        23,
        "Ss,4 -52 14 -36 38 0 46 36 38 52 14;
         Ps,3 -54 14 -46 -26 -40 -32 -42 -66 42 -66 54 14; d_,9; sS,5 -45 -40 45 -40; sS,5 -50 -6 50 -6;
         gp -42 -64 -10 -70 42 -64 45 -46 38 -30 32 -46 24 -44 20 -4 13 -6 10 -46 -4 -44 -8 -26 -14 -28 -16 -48 -40 -48;
         ow 28 -58 6 3; Ps,4 -60 8 60 8 60 20 -60 20; sS,3 -50 16 50 16",
    ),
    // Works safe, works never
    (
        25,
        "Py,14 -56 12 -55 -14 -38 -42 0 -56 38 -42 55 -14 56 12; d_,9; Py,5 -11 -10 -10 -60 10 -60 11 -10;
         sk,3 22 -46 30 -36 24 -28 34 -20 30 -12; Pw,2 -44 -28 -26 -34 -22 -18 -40 -12; sr,4 -38 -25 -28 -21; sr,4 -29 -28 -36 -17;
         Py,6 -76 2 76 2 76 18 -76 18; pk -66 4 -54 4 -62 16 -74 16; pk -42 4 -30 4 -38 16 -50 16; pk -18 4 -6 4 -14 16 -26 16;
         pk 6 4 18 4 10 16 -2 16; pk 30 4 42 4 34 16 22 16; pk 54 4 66 4 58 16 46 16",
    ),
    // One ear has lost an argument
    (
        28,
        "Pf,4 14 12 44 -30 64 -58 74 -14 82 36; pP,3 36 6 60 -34 66 -4 70 20; d_,8;
         Pf,4 -14 12 -40 -26 -48 -46 -58 -36 -56 -28 -68 -34 -76 -4 -82 36; pP,3 -36 8 -46 -14 -62 -16 -66 0 -70 20; d_,8;
         Ay,5 74 2 9 10 -110 130; sF,4 28 -2 42 -20",
    ),
    // Strapped on
    (
        29,
        "Pb,5 -46 12 -34 -24 -10 -58 12 -78 44 -96 32 -66 40 -58 30 -46 34 -18 48 12; d_,9;
         cB,5 -20 -10 0 -18 4 -4; cB,5 -14 -26 4 -34 10 -22; sB,4 -14 -46 -4 -40 0 -50; st,4 -26 -24 -8 -50;
         Pt,2 -58 0 58 -2 60 16 -56 18; sW,3 -46 8 -30 4; sW,3 10 10 26 6; sW,3 30 11 44 7",
    ),
    // A sombrero after a hailstorm
    (
        32,
        "Pc,13 -36 8 -28 -50 -16 -76 16 -76 28 -50 36 8; d_,9; pR -34 -2 -31 -22 31 -22 34 -2; sy,4 -30 -12 -20 -6 -10 -16 0 -6 10 -16 20 -6 30 -12;
         Sc,3 8 -76 14 -90; Sc,3 -2 -76 -6 -92;
         Pc,5 -110 -24 -94 -8 -64 2 64 2 94 -8 110 -24 102 4 86 14 78 8 70 18 48 22 -50 22 -92 12 -88 4 -100 2;
         cC,4 -88 2 -50 12 0 13 60 11; sC,3 -98 -8 -92 0; sk,3 28 22 24 14 30 10; ok -30 11 4 3",
    ),
    // Yesterday's paper, folded
    (
        35,
        "Pw,1 -36 -10 0 -80 36 -10; pW 0 -78 34 -10 0 -10; d_,8; sS,3 -14 -34 -6 -34; sS,3 -20 -24 -6 -24; sS,3 8 -40 14 -40; sS,3 8 -28 20 -28;
         Pw,1 -88 -30 -40 -12 40 -12 70 -23 74 -16 88 -30 48 20 -48 20; pW 4 -12 40 -12 70 -23 74 -16 84 -27 47 19 4 19; d_,8;
         pk -52 -6 -8 -6 -8 2 -46 2; sS,3 -42 8 -8 8; sS,3 -38 14 -8 14; sS,3 14 -4 34 -4; sS,3 14 4 46 4; sS,3 14 12 40 12",
    ),
];

const PROPELLER_CAP: &str = "Ss,6 0 -44 0 -62; Pr,14 -54 14 -53 -12 -37 -38 0 -49 37 -38 53 -12 54 14; d_,9;
    pc,5 -18 14 -16 -20 -5 -47 5 -47 16 -20 18 14; Pb,2 -46 -10 -30 -18 -24 -2 -40 6; sw,3 -44 -4 -36 -6; sw,3 -32 -12 -28 -8;
    PR,5 -58 8 58 8 58 18 -58 18";
const PROPELLER: &str =
    "Py,4 -58 -9 -8 -4 8 -4 46 -9 40 -2 48 4 10 4 -10 4 -56 7; sY,4 -48 0 -14 0; OS 0 0 7 7";
const HALO_WIRE: &str = "Ss,4 30 14 44 -2 36 -14 46 -28 40 -40";
const HALO: &str = "Ay,10 0 -46 46 14 0 360; aY,4 0 -43 45 14 20 150; aw,3 0 -49 45 13 190 260; Pt -8 -40 8 -42 10 -24 -6 -22";
const ANTENNA: &str = "Sf,5 0 6 3 -20 -3 -40 0 -62; Og 0 -68 13 13; d_,7; ow -4 -73 3 3";
const ANTENNA_BENT: &str = "Sf,5 0 6 -2 -30 8 -48 26 -56; Og 32 -58 12 12; d_,7; ow 28 -62 3 3; Pt -9 -30 6 -34 8 -20 -7 -16";
const BEANIE: &str = "Pq,16 -56 8 -53 -28 -36 -56 0 -70 36 -56 53 -28 56 8; d_,9;
    sw,6 -48 -26 -36 -40 -22 -26 -8 -40 6 -26 20 -40 34 -26 46 -38; Pp,2 10 -60 28 -54 22 -38 6 -44; sk,3 12 -62 9 -54; sk,3 26 -42 22 -34;
    PQ,8 -62 -6 62 -6 62 20 -62 20; sq,4 -44 -1 -44 14; sq,4 -28 -1 -28 14; sq,4 -12 -1 -12 14; sq,4 4 -1 4 14; sq,4 20 -1 20 14;
    sq,4 36 -1 36 14; sq,4 50 -1 50 14";
const POMPOM: &str =
    "Pw,2 0 -24 8 -13 21 -15 16 -3 23 9 10 9 4 22 -5 12 -19 15 -15 2 -24 -7 -11 -10; d_,8";
const MORTARBOARD: &str =
    "Pf,4 -42 -20 42 -20 46 14 -46 14; d_,9; PF,2 -92 -32 0 -58 92 -32 40 -18 34 -24 28 -14 0 -6;
    sf,4 -70 -32 0 -52; sk,4 44 -26 34 -30 24 -22; ok 62 -34 4 3; sy,5 0 -33 62 -30";
const TASSEL: &str = "Sy,4 0 0 0 28; Py,2 -7 26 7 26 10 48 4 44 0 50 -4 44 -10 47; sY,3 -3 32 -4 42; sY,3 4 32 4 42; oY 0 27 7 3";
const WREATH: &str = "CG,8 -76 18 -50 0 0 -12 50 0 76 18; Pg,3 -84 -6 -70 -10 -64 8 -78 6; Pn,3 80 -4 88 14 78 26 68 12;
    Pg,3 -18 -30 -4 -44 0 -26 -10 -18; Pg,3 18 -34 28 -42 26 -20 14 -20";
const ROSE: &str = "Gr 0 -24 20 -18 25 2 14 20 -8 22 -24 8 -20 -14; d_,8; cR,4 -10 4 -8 -10 6 -10 10 2 2 8 -4 2; cR,4 -16 12 0 17 16 8;
    pn 14 20 20 30 6 22";
const DAISY: &str =
    "Ow 0 -17 8 11; Ow 16 -5 11 8 -18; Ow 10 14 9 11 -36; Ow -16 -5 11 8 18; Ow -9 15 6 10 36;
    ow 0 -17 8 11; ow 16 -5 11 8 -18; oy 0 0 9 9; oY 2 3 5 4";
const BUNNY_BAND: &str = "Cf,8 -58 18 -30 0 0 -8 30 0 58 18";
const BUNNY_EAR: &str = "Pw,9 -18 6 -26 -50 -20 -88 -4 -106 12 -86 16 -50 14 6; d_,9; pp,6 -8 -6 -14 -50 -5 -86 5 -50 5 -6; d_,8;
    sk,3 -14 -66 2 -60; sk,3 -10 -72 -11 -56; sk,3 -3 -70 -4 -54";
const BUNNY_FLOP: &str =
    "Pw,9 -14 6 -16 -52 0 -74 24 -78 48 -62 66 -28 60 -10 48 -16 34 -40 20 -48 14 6; d_,9;
    pp,5 22 -66 42 -54 56 -28 54 -20 40 -42 24 -54; Pt -20 -40 14 -46 16 -32 -18 -26";
const CLOUD: &str = "Gs -54 14 -62 -4 -44 -20 -34 -36 -10 -38 6 -30 26 -36 42 -18 60 -6 54 14 26 18 0 14 -26 18; d_,9;
    ct,5 -42 -10 -30 -26 -14 -28; sk,5 -26 -12 -10 -6; sk,5 22 -12 8 -6; ok -16 0 4 5; ok 14 0 4 5; ak,4 -1 12 7 5 190 350";
const RAINDROP: &str = "Pb,3 0 -12 6 2 3 8 -3 8 -6 2";
const BOLT: &str = "Py,1 -4 10 14 10 6 28 18 28 -8 62 -2 36 -14 36";
const FEZ: &str = "Pr,4 -45 14 -40 -20 -36 -26 -34 -58 32 -60 45 14; d_,9; sR,4 -42 2 42 2; Pc,2 -30 -44 -12 -46 -10 -28 -28 -26;
    sk,3 -34 -38 -26 -37; sk,3 -16 -33 -6 -32; sr,4 0 -56 28 -56; Sf,4 0 -62 36 -56";
const CAKE: &str = "Pu,3 -54 -14 30 -14 34 0 54 4 54 18 -54 18; d_,9; pw,2 -54 0 30 0 30 6 -54 6;
    Pp,3 -42 -44 22 -44 26 -16 -42 -16; d_,8; gw -44 -44 -20 -50 10 -48 26 -42 24 -30 16 -36 8 -26 0 -36 -10 -22 -20 -36 -30 -28 -38 -36;
    pk,1 34 0 44 2 44 16 36 14; ow 48 12 3 3; Sb,8 -26 -46 -26 -62; Sg,8 0 -46 0 -56; Sy,8 24 -46 24 -62; cS,3 0 -66 5 -76 -4 -84 2 -94";
const CANDLE_FLAME: &str = "Go 0 -20 7 -6 5 4 -5 4 -7 -6; oy 0 -2 3 5";
const JESTER_TOP: &str = "Pv,5 -28 0 -22 -38 -2 -72 14 -70 14 -40 28 0; d_,8; Oy 6 -76 11 11; sk,3 0 -74 12 -74; ok 6 -70 2 3";
const JESTER_LEFT: &str = "Pr,7 20 14 14 -44 -22 -60 -56 -48 -78 -16 -66 -10 -48 -24 -32 -20 -30 14; d_,9; Oy -76 -10 11 11; sk,3 -83 -8 -69 -8; ok -76 -4 2 3";
const JESTER_RIGHT: &str = "Pq,7 -20 14 -14 -44 22 -60 56 -50 80 -22 70 -12 48 -26 32 -20 30 14; d_,9; Sw,3 75 -17 78 -6; Pc,2 24 -46 42 -44 40 -28 22 -30;
    sk,3 20 -40 28 -39; sk,3 38 -34 46 -33";
const JESTER_BAND: &str = "Pc,5 -58 0 58 0 58 18 -58 18; pR -40 1 -30 9 -40 17 -50 9; pR -14 1 -4 9 -14 17 -24 9; pR 12 1 22 9 12 17 2 9; pR 38 1 48 9 38 17 28 9";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hat_can_be_cut_and_dyed() {
        let mut arts = vec![
            PROPELLER_CAP,
            PROPELLER,
            HALO_WIRE,
            HALO,
            ANTENNA,
            ANTENNA_BENT,
            BEANIE,
            POMPOM,
            MORTARBOARD,
            TASSEL,
            WREATH,
            ROSE,
            DAISY,
            BUNNY_BAND,
            BUNNY_EAR,
            BUNNY_FLOP,
            CLOUD,
            RAINDROP,
            BOLT,
            FEZ,
            CAKE,
            CANDLE_FLAME,
            JESTER_TOP,
            JESTER_LEFT,
            JESTER_RIGHT,
            JESTER_BAND,
        ];
        arts.extend(STILL.iter().map(|s| s.1));
        let mut wrong = vec![];
        for art in arts {
            if let Err(e) = Stencil::cut(art, None) {
                wrong.push(e);
            }
            for shape in art.split(';') {
                let letter = shape.trim().as_bytes()[1];
                if letter != b'_' && dye(letter) == rgb(0xff00ff) {
                    wrong.push(format!("no colour for {shape:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        for hat in 0..HATS {
            assert_eq!(wear(hat, Xf::IDENTITY, 30.0, 0.0, 0.0, 0.0).pieces.is_empty(), hat == 0);
        }
    }
}
