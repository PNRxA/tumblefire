//! Five typefaces, each with one job. All are vendored in `godot/assets/fonts/`, with their
//! licences.

use godot::classes::Font;
use godot::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// Rubik Wet Paint: the name of the game, and nothing else.
    Logo,
    /// Rubik Dirt: titles, countdowns, results. Its dirt turns to noise below [`TITLE_FROM`].
    Title,
    /// Saira Stencil One: names, buttons, numbers, card names. In capitals on buttons and cards.
    Stencil,
    /// Barlow Condensed SemiBold: everything that is read, at 19 pixels or more on cards.
    Read,
    /// Sedgwick Ave Display: tags on walls. Decoration, never information.
    Wall,
}

/// Smallest size of [`Type::Title`]; the same text is set in [`Type::Stencil`] below it.
pub const TITLE_FROM: f32 = 44.0;

#[derive(Clone)]
pub struct Fonts {
    logo: Gd<Font>,
    title: Gd<Font>,
    stencil: Gd<Font>,
    read: Gd<Font>,
    wall: Gd<Font>,
}

impl Fonts {
    pub fn load() -> Self {
        let font = |name: &str| load::<Font>(&format!("res://assets/fonts/{name}.ttf"));
        Self {
            logo: font("RubikWetPaint-Regular"),
            title: font("RubikDirt-Regular"),
            stencil: font("SairaStencilOne-Regular"),
            read: font("BarlowCondensed-SemiBold"),
            wall: font("SedgwickAveDisplay-Regular"),
        }
    }
    pub fn get(&self, which: Type) -> &Gd<Font> {
        match which {
            Type::Logo => &self.logo,
            Type::Title => &self.title,
            Type::Stencil => &self.stencil,
            Type::Read => &self.read,
            Type::Wall => &self.wall,
        }
    }
}

/// How wide a line will be.
pub fn measure(font: &Gd<Font>, text: &str, size: f32) -> f32 {
    font.get_string_size_ex(text).font_size(size.round() as i32).done().x
}
