//! Colours per [`Theme`]: [`palette`] for what is there, [`scenery`] for the picture behind it.

use super::brush::rgb;
use crate::style::colors::{self, CONCRETE, CONCRETE_LOW, PAPER_WHITE, YELLOW};
use godot::builtin::Color;
use tumblefire_core::protocol::{RosterEntry, Theme};

#[derive(Clone, Copy)]
pub struct Palette {
    pub theme: Theme,
    /// Top, middle, bottom.
    pub sky: [Color; 3],
    /// Background silhouettes, furthest first.
    pub far: Color,
    pub mid: Color,
    pub near: Color,
    /// Platform fill, top to bottom.
    pub body: [Color; 2],
    /// What platforms are covered with, and its highlight.
    pub cap: Color,
    pub cap_light: Color,
    /// Outline of terrain, props and pads.
    pub line: Color,
    pub accent: Color,
    pub dust: Color,
}

/// Everything solid is made of the same concrete; what differs is the can that was used on it.
pub fn palette(theme: Theme) -> Palette {
    Palette {
        body: [rgb(CONCRETE), rgb(CONCRETE_LOW)],
        cap: rgb(colors::site(theme).spray),
        cap_light: rgb(PAPER_WHITE),
        line: rgb(INK),
        accent: rgb(YELLOW),
        dust: rgb(0xd8d0be),
        ..scenery(theme)
    }
}

/// What the scenery is painted with. These colours never reach the screen: the shader of the
/// billboard prints brightness as sheets of paper in the colours of the [`colors::Site`], and
/// warm light (more red than blue) as a second ink.
pub fn scenery(theme: Theme) -> Palette {
    let p = |c: [u32; 12]| Palette {
        theme,
        sky: [rgb(c[0]), rgb(c[1]), rgb(c[2])],
        far: rgb(c[3]),
        mid: rgb(c[4]),
        near: rgb(c[5]),
        body: [rgb(c[6]), rgb(c[7])],
        cap: rgb(c[8]),
        cap_light: rgb(c[9]),
        line: rgb(c[10]),
        accent: rgb(c[11]),
        dust: rgb(c[9]),
    };
    match theme {
        Theme::Dusk => p([
            0x231c42, 0x53376c, 0xa35d74, 0x5b3d6e, 0x3f2d5a, 0x2c2147, 0x6a5a9e, 0x453a70,
            0xa691ea, 0xd3c6ff, 0x17112b, 0xffc46b,
        ]),
        Theme::Foundry => p([
            0x1f1614, 0x40261e, 0x8a4526, 0x54301f, 0x38211a, 0x261613, 0x75635d, 0x4a3c39,
            0xe0893f, 0xffc27a, 0x150d0c, 0xff8a3d,
        ]),
        Theme::Glacier => p([
            0x122a42, 0x24546f, 0x5a97aa, 0x3b7189, 0x2b5b74, 0x1d4159, 0x5a94b4, 0x386889,
            0xe4f5fc, 0xffffff, 0x0d2030, 0x8ff0ff,
        ]),
        Theme::Meadow => p([
            0x1f5063, 0x3d8179, 0x9ab87e, 0x4b8c6d, 0x357255, 0x255641, 0x8a6548, 0x5e4334,
            0x7fcf57, 0xbdf08a, 0x17281f, 0xffe27a,
        ]),
        Theme::Neon => p([
            0x0d0b1c, 0x1f153d, 0x481e60, 0x33225e, 0x221845, 0x151031, 0x322c60, 0x1f1a3e,
            0x3fe6d6, 0xc8fff8, 0x06050d, 0xff4fd8,
        ]),
        Theme::Desert => p([
            0x4d3042, 0x92523f, 0xd69658, 0xb06a44, 0x8b4e3c, 0x633632, 0xb88052, 0x87563b,
            0xf0cd86, 0xffebbd, 0x2e1719, 0xffd36b,
        ]),
        Theme::Lagoon => p([
            0x12394f, 0x1f7480, 0xe9a273, 0x2c6f7a, 0x1c5561, 0x123c49, 0x94694a, 0x5f4236,
            0xf0d49a, 0xfff0c9, 0x1c1a24, 0xffb35c,
        ]),
        Theme::Orbit => p([
            0x080a1a, 0x141736, 0x2c2456, 0x2a3166, 0x1f2550, 0x141837, 0x5d6b96, 0x343d63,
            0xc3cff0, 0xffffff, 0x0a0c1c, 0xff8b4a,
        ]),
        Theme::Cloudtop => p([
            0x2766ad, 0x4f97cf, 0x9fcfe6, 0x74b1dc, 0x8fc4e6, 0xb4d9ef, 0x9a6a52, 0x634138,
            0x8edb6a, 0xd2f7a0, 0x1d2a45, 0xffe07a,
        ]),
        Theme::Carnival => p([
            0x0c1033, 0x1c2358, 0x49306b, 0x232a66, 0x1b2154, 0x12163d, 0x96405a, 0x5e2645,
            0xf3c24a, 0xffeaa6, 0x120c22, 0xffd45e,
        ]),
        Theme::Candy => p([
            0x8a5a9c, 0xc47fae, 0xf0b3b8, 0xb46fa6, 0x9c5f98, 0x7d4a85, 0x8a5340, 0x5c342c,
            0xffd9e8, 0xffffff, 0x33172c, 0x8ff0d0,
        ]),
        Theme::Fungus => p([
            0x061517, 0x0d2b2e, 0x1a4a45, 0x113539, 0x0d2a30, 0x081d22, 0x56506f, 0x322e47,
            0x4fc99a, 0xb8ffd6, 0x070d12, 0xc58aff,
        ]),
        Theme::Playroom => p([
            0x7f8fa0, 0xa9a899, 0xcdb48e, 0x8c8f94, 0x76808c, 0x5d6878, 0x3f74b8, 0x2b5189,
            0xf2ead8, 0xffffff, 0x1c2233, 0xffc83d,
        ]),
    }
}

/// The brightest part of the sky.
pub fn lightest(p: &Palette) -> Color {
    let [_, mid, low] = p.sky;
    if colors::brightness(mid) > colors::brightness(low) { mid } else { low }
}

pub fn player_color(r: &RosterEntry) -> Color {
    colors::player(r.look.color)
}

pub use crate::style::colors::{INK, STEEL, WOOD};
// Colours that mean the same everywhere.
pub const HEAL: u32 = 0x8dff7a;
pub const POISON: u32 = 0x9be22d;
pub const FIRE: u32 = 0xff8a1f;
pub const ICE: u32 = 0x9fe8ff;
pub const DANGER: u32 = 0xf0322f;
pub const SHIELD: u32 = 0x7fd4ff;
