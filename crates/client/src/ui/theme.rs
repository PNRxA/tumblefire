//! The Godot theme: fonts, and the looks of controls that are not custom-drawn.

use super::kit::{self, Fonts, GREY, INK, PANEL_HI, PAPER, YELLOW, rgb};
use crate::style::fonts::Type;
use godot::classes::{
    Image, ImageTexture, StyleBox, StyleBoxEmpty, StyleBoxFlat, Texture2D, Theme, image,
};
use godot::prelude::*;

/// Cut straight, like a strip of tape.
fn flat(bg: Color, border: Color, width: i32) -> Gd<StyleBox> {
    let mut s = StyleBoxFlat::new_gd();
    s.set_bg_color(bg);
    s.set_border_color(border);
    s.set_border_width_all(width);
    s.set_anti_aliased(false);
    s.upcast()
}

/// Invisible, but with a size: slider knobs are drawn by `kit::slider`.
fn blank(size: i32) -> Gd<Texture2D> {
    let image = Image::create_empty(size, size, false, image::Format::RGBA8).expect("valid size");
    ImageTexture::create_from_image(&image).expect("valid image").upcast()
}

pub fn build(fonts: &Fonts) -> Gd<Theme> {
    let mut t = Theme::new_gd();
    t.set_default_font(fonts.get(Type::Read));
    t.set_default_font_size(26);

    let empty: Gd<StyleBox> = StyleBoxEmpty::new_gd().upcast();
    for name in ["normal", "hover", "pressed", "hover_pressed", "disabled", "focus"] {
        t.set_stylebox(name, "Button", &empty);
    }
    t.set_font("font", "Button", fonts.get(Type::Stencil));

    for name in ["slider", "grabber_area", "grabber_area_highlight", "focus"] {
        t.set_stylebox(name, "HSlider", &empty);
    }
    let knob = blank(34);
    for name in ["grabber", "grabber_highlight", "grabber_disabled"] {
        t.set_icon(name, "HSlider", &knob);
    }

    // Text is typed on paper.
    let (ink, paper) = (rgb(INK), rgb(PAPER));
    t.set_stylebox("normal", "LineEdit", &flat(paper, ink, 4));
    t.set_stylebox("read_only", "LineEdit", &flat(rgb(PANEL_HI), ink, 4));
    let mut ring = StyleBoxFlat::new_gd();
    ring.set_draw_center(false);
    ring.set_border_color(rgb(YELLOW));
    ring.set_border_width_all(5);
    ring.set_expand_margin_all(4.0);
    t.set_stylebox("focus", "LineEdit", &ring);
    t.set_font("font", "LineEdit", fonts.get(Type::Stencil));
    t.set_color("font_selected_color", "LineEdit", ink);
    t.set_color("font_uneditable_color", "LineEdit", paper);
    t.set_color("font_color", "LineEdit", ink);
    t.set_color("font_placeholder_color", "LineEdit", rgb(GREY));
    t.set_color("caret_color", "LineEdit", rgb(kit::RED));
    t.set_color("selection_color", "LineEdit", rgb(YELLOW));
    t.set_constant("caret_width", "LineEdit", 4);
    t
}
