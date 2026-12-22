//! Every colour that has a meaning. Nobody else writes down hexadecimal numbers for paper, ink,
//! players, teams, rarities or good and bad.

use crate::arena::brush::{darker, fade, mix, rgb};
use godot::builtin::Color;
use tumblefire_core::cards::Rarity;
use tumblefire_core::protocol::{PLAYER_COLORS, Theme};

// ---------------------------------------------------------------- ink, paper, stone

/// Outlines, and most lettering.
pub const INK: u32 = 0x141214;
/// Wells and rows on a panel.
pub const NIGHT: u32 = 0x2b2729;
/// The face of panels.
pub const PANEL: u32 = 0x1c1a1c;
pub const PAPER: u32 = 0xf4ecd9;
/// Rims of stickers, bare edges.
pub const PAPER_WHITE: u32 = 0xf6efdf;
/// Cheaper paper, for edges and lines.
pub const PAPER_EDGE: u32 = 0xe9dfc9;
/// Lettering on ink that is not important.
pub const QUIET: u32 = 0xb9b1a0;
pub const CONCRETE: u32 = 0xa3a19c;
/// What concrete is at the foot of a wall: ink, nearly.
pub const CONCRETE_LOW: u32 = 0x1a181a;
pub const STEEL: u32 = 0x9b9a98;
pub const STEEL_LIGHT: u32 = 0xd8d4ca;
pub const RUST: u32 = 0x9a4a22;
pub const WOOD: u32 = 0xa8804f;

// ---------------------------------------------------------------- signals

/// Barrier tape, and whatever is selected.
pub const YELLOW: u32 = 0xffc21a;
pub const YELLOW_LOW: u32 = 0xc8890c;
/// The colour of the can that crosses things out.
pub const PINK: u32 = 0xff2d78;
pub const ORANGE: u32 = 0xff5a1f;
pub const GREEN: u32 = 0x5fbf2a;
pub const BLUE: u32 = 0x27a4dc;
pub const RED: u32 = 0xf0322f;
pub const GREY: u32 = 0x6c6761;
/// Upsides and downsides, on ink and on paper.
pub const GOOD: u32 = 0x9be36a;
pub const BAD: u32 = 0xff8a70;
pub const GOOD_ON_PAPER: u32 = 0x1c6b1f;
pub const BAD_ON_PAPER: u32 = 0xb51a10;
/// The two plates that come apart when the tape is damaged.
pub const PLATE_RED: u32 = 0xff1838;
pub const PLATE_BLUE: u32 = 0x18d0ff;
/// Packing tape; see-through.
pub const TAPE: u32 = 0xe8d9a0;

/// Barrier tape on cards.
pub fn rarity(r: Rarity) -> Color {
    rgb(match r {
        Rarity::Common => 0xe4dccb,
        Rarity::Uncommon => 0x4fd39a,
        Rarity::Rare => YELLOW,
    })
}

// ---------------------------------------------------------------- players and teams

/// The colour of a player. All eight can be told apart with any of the usual kinds of colour
/// blindness (there is a test), and each has a [`Mark`] of its own as well.
pub fn player(color: u8) -> Color {
    rgb(PLAYER_COLORS[color as usize % PLAYER_COLORS.len()])
}

/// What goes with a player's colour for those who cannot rely on it: a doodle, for
/// [`super::ink::mark`]. On name tags, in the HUD, and at the edge of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Cross,
    Wave,
    Crown,
    Bolt,
    Drop,
    Heart,
    Square,
    Ring,
}
pub fn player_mark(color: u8) -> Mark {
    use Mark::*;
    [Cross, Wave, Crown, Bolt, Drop, Heart, Square, Ring][color as usize % 8]
}

/// Teams differ in brightness as well as in hue; their emblems are in [`crate::ui::teams`].
pub const TEAMS: [u32; 4] = [0x43b8ff, 0xf4511e, 0xffe14a, 0x9d5cf0];

/// Ink or paper, whichever can be read on `back`.
pub fn lettering_on(back: Color) -> Color {
    if brightness(back) > 0.41 { rgb(INK) } else { rgb(PAPER) }
}
/// 0..1, as the eye sees it.
pub fn brightness(c: Color) -> f32 {
    0.3 * c.r + 0.59 * c.g + 0.11 * c.b
}
/// Difference between the strongest and the weakest channel.
pub fn chroma(c: Color) -> f32 {
    c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b)
}

/// The same thing after years outside: for props and hats that were painted in bright colours.
pub fn worn(c: Color) -> Color {
    let l = brightness(c);
    let grey = Color::from_rgb(l * 1.02, l, l * 0.94);
    let out = darker(mix(c, grey, if chroma(c) > 0.5 { 0.2 } else { 0.5 }), 0.14);
    fade(out, 1.0).with_alpha(c.a)
}

// ---------------------------------------------------------------- themes

/// What a theme brings along: a poster behind the arena, a wall that it is pasted on, a lamp, and
/// a can of spray paint for the edges that one can stand on.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    /// Brightness about 0.45, saturation at most 0.35: players are in front of it.
    pub paper: u32,
    pub ink: u32,
    pub wall: u32,
    pub lamp: u32,
    pub spray: u32,
}

pub fn site(theme: Theme) -> Site {
    let s = |paper, ink, wall, lamp, spray| Site { paper, ink, wall, lamp, spray };
    match theme {
        Theme::Dusk => s(0x8d7488, 0x35273c, 0x5f5a68, 0xffa64a, 0xe23f8f),
        Theme::Foundry => s(0xbd9a72, 0x39261f, 0x665a52, 0xff8a30, 0xf26a1b),
        Theme::Glacier => s(0x74909c, 0x243640, 0x56636b, 0xbfe4ff, 0x2fb7e6),
        Theme::Meadow => s(0x93a072, 0x2a3a2a, 0x5c6257, 0xffd070, 0x8fd62a),
        Theme::Neon => s(0x746c8e, 0x26203a, 0x4e4b60, 0xff5fc0, 0x17d9c4),
        Theme::Desert => s(0xa38a63, 0x43301f, 0x6f6152, 0xffb050, 0xf0a818),
        Theme::Lagoon => s(0x6f9088, 0x1f3634, 0x52646a, 0xffa860, 0x18bfa8),
        Theme::Orbit => s(0x74788c, 0x23253a, 0x53545f, 0xb8c4ff, 0x8f63f0),
        Theme::Cloudtop => s(0xbdb5a2, 0x46566c, 0x6d747a, 0xffe2a8, 0x3f8ff0),
        Theme::Carnival => s(0x8a7466, 0x33202c, 0x5d5058, 0xffc46a, 0xf3c24a),
        Theme::Candy => s(0xa8909a, 0x48303e, 0x6b5c66, 0xffd0dc, 0xff8fc0),
        Theme::Fungus => s(0x66807a, 0x1e302e, 0x48565a, 0x9fffd0, 0x4fc99a),
        Theme::Playroom => s(0xa39a86, 0x34384a, 0x6a6a70, 0xffe0a0, 0x3f74d8),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Rgb = [f32; 3];
    const THEMES: u8 = 13;

    fn linear(hex: u32) -> Rgb {
        [16, 8, 0].map(|s| {
            let c = ((hex >> s) & 255) as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        })
    }
    fn times(m: [Rgb; 3], v: Rgb) -> Rgb {
        m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
    }
    /// Nobody, then complete protanopia, deuteranopia and tritanopia (Machado and others, 2009).
    const EYES: [[Rgb; 3]; 4] = [
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        [[0.1523, 1.0526, -0.2049], [0.1145, 0.7863, 0.0992], [-0.0039, -0.0481, 1.0520]],
        [[0.3673, 0.8606, -0.2280], [0.2801, 0.6725, 0.0474], [-0.0118, 0.0429, 0.9689]],
        [[1.2555, -0.0767, -0.1788], [-0.0784, 0.9308, 0.1476], [0.0047, 0.6914, 0.3039]],
    ];
    /// How far apart two colours look, in OKLab.
    fn apart(a: u32, b: u32, eyes: [Rgb; 3]) -> f32 {
        let lab = |hex| {
            let seen = times(eyes, linear(hex)).map(|v| v.clamp(0.0, 1.0));
            let cones = [
                [0.41222, 0.53633, 0.05145],
                [0.21190, 0.68070, 0.10740],
                [0.08830, 0.28172, 0.62998],
            ];
            let cones = times(cones, seen).map(|v| v.max(0.0).cbrt());
            let lab = [
                [0.21045, 0.79362, -0.00407],
                [1.97800, -2.42859, 0.45059],
                [0.02590, 0.78277, -0.80868],
            ];
            times(lab, cones)
        };
        let (a, b): (Rgb, Rgb) = (lab(a), lab(b));
        a.iter().zip(b).map(|(p, q)| (p - q).powi(2)).sum::<f32>().sqrt()
    }

    #[test]
    fn players_and_teams_can_be_told_apart_by_everybody() {
        for (colors, least) in [(&PLAYER_COLORS[..], 0.07), (&TEAMS[..], 0.12)] {
            for (i, &a) in colors.iter().enumerate() {
                for &b in &colors[..i] {
                    for (k, eyes) in EYES.into_iter().enumerate() {
                        let d = apart(a, b, eyes);
                        assert!(d > least, "{a:06x} and {b:06x} are {d} apart for eyes {k}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_player_has_a_mark_of_their_own() {
        for a in 0..8 {
            for b in 0..a {
                assert_ne!(player_mark(a), player_mark(b));
            }
        }
    }

    #[test]
    fn names_can_be_read_on_their_tags() {
        for c in 0..8 {
            let back = player(c);
            let text = lettering_on(back);
            let light = |c: Color| {
                let c = linear(
                    ((c.r * 255.0) as u32) << 16
                        | ((c.g * 255.0) as u32) << 8
                        | (c.b * 255.0) as u32,
                );
                0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
            };
            let (a, b) = (light(back) + 0.05, light(text) + 0.05);
            assert!(a.max(b) / a.min(b) > 4.0, "player {c}: {}", a.max(b) / a.min(b));
        }
    }

    #[test]
    fn walls_and_paper_leave_colour_to_the_players() {
        for t in (0..THEMES).map(|i| THEME_LIST[i as usize]) {
            let s = site(t);
            for hex in [s.paper, s.wall] {
                let c = [16, 8, 0].map(|k| ((hex >> k) & 255) as f32 / 255.0);
                let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
                assert!((hi - lo) / hi <= 0.41, "{t:?}: {hex:06x}");
            }
        }
    }
    const THEME_LIST: [Theme; THEMES as usize] = [
        Theme::Dusk,
        Theme::Foundry,
        Theme::Glacier,
        Theme::Meadow,
        Theme::Neon,
        Theme::Desert,
        Theme::Lagoon,
        Theme::Orbit,
        Theme::Cloudtop,
        Theme::Carnival,
        Theme::Candy,
        Theme::Fungus,
        Theme::Playroom,
    ];
}
