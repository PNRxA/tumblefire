//! POST NO BILLS: the one look of the game, and the kit that it is made with.
//!
//! *The world is concrete. Everything that talks is a poster. Hard hits hurt the tape.*
//!
//! 1. Solid things are concrete or steel, and words are on paper.
//! 2. Strong colour belongs to players, bullets, spray paint and danger. Walls and paper keep
//!    their saturation below about 0.35.
//! 3. Damage is an event. The picture is clean until something hits hard.
//!
//! One module per concern, all of them without knowledge of the game's rules:
//!
//! * [`colors`] - the palette, colours and marks of players and teams, colours per theme.
//! * [`ink`] - lines, edges and prints: torn outlines, doodles, stripes, dots, drips, scratches.
//! * [`paper`] - what is made of paper: scraps, tape, strips to tear off, bursts.
//! * [`surfaces`] - what is solid: poured concrete, painted steel, planks, a coat of spray paint.
//! * [`fonts`] - which typeface says what, and from which size.
//! * [`finish`] - shaders, and the last pass over the whole picture.
//!
//! They paint into a [`crate::arena::brush::Brush`], in the arena and in the interface alike
//! (there with [`crate::ui::kit::Pen::cached`], as most things keep still). Panels, buttons and
//! everything else that menus are made of are in [`crate::ui::kit`]. `docs/style.md` tells how to
//! give something new its looks.

pub mod colors;
pub mod finish;
pub mod fonts;
pub mod ink;
pub mod paper;
pub mod surfaces;
