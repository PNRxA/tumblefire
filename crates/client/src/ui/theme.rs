//! The Godot theme: fonts, and the looks of controls that are not custom-drawn.

use super::kit::{self, CREAM, Fonts, INK, LILAC, PANEL_HI, YELLOW, rgb};
use godot::classes::{
    Font, FontVariation, Image, ImageTexture, StyleBox, StyleBoxEmpty, StyleBoxFlat,
    TextServerManager, Texture2D, Theme, image,
};
use godot::prelude::*;

pub fn fonts() -> Fonts {
    let display: Gd<Font> = load("res://assets/fonts/LilitaOne-Regular.ttf");
    let fredoka: Gd<Font> = load("res://assets/fonts/Fredoka-Variable.ttf");
    let mut body = FontVariation::new_gd();
    body.set_base_font(&fredoka);
    let server = TextServerManager::singleton().get_primary_interface().expect("always there");
    let weight: VarDictionary = vdict! { server.name_to_tag("wght") => 560 };
    body.set_variation_opentype(&weight.upcast_any_dictionary());
    Fonts { display, body: body.upcast() }
}

fn flat(bg: Color, border: Color, width: i32, radius: i32) -> Gd<StyleBox> {
    let mut s = StyleBoxFlat::new_gd();
    s.set_bg_color(bg);
    s.set_border_color(border);
    s.set_border_width_all(width);
    s.set_corner_radius_all(radius);
    s.set_corner_detail(10);
    s.upcast()
}

/// Invisible, but with a size: slider knobs are drawn by `kit::slider`.
fn blank(size: i32) -> Gd<Texture2D> {
    let image = Image::create_empty(size, size, false, image::Format::RGBA8).expect("valid size");
    ImageTexture::create_from_image(&image).expect("valid image").upcast()
}

pub fn build(fonts: &Fonts) -> Gd<Theme> {
    let mut t = Theme::new_gd();
    t.set_default_font(&fonts.body);
    t.set_default_font_size(26);

    let empty: Gd<StyleBox> = StyleBoxEmpty::new_gd().upcast();
    for name in ["normal", "hover", "pressed", "hover_pressed", "disabled", "focus"] {
        t.set_stylebox(name, "Button", &empty);
    }
    t.set_font("font", "Button", &fonts.display);

    for name in ["slider", "grabber_area", "grabber_area_highlight", "focus"] {
        t.set_stylebox(name, "HSlider", &empty);
    }
    let knob = blank(34);
    for name in ["grabber", "grabber_highlight", "grabber_disabled"] {
        t.set_icon(name, "HSlider", &knob);
    }

    let ink = rgb(INK);
    t.set_stylebox("normal", "LineEdit", &flat(ink, rgb(PANEL_HI), 4, 18));
    t.set_stylebox("read_only", "LineEdit", &flat(ink, ink, 4, 18));
    let mut ring = StyleBoxFlat::new_gd();
    ring.set_draw_center(false);
    ring.set_border_color(rgb(YELLOW));
    ring.set_border_width_all(4);
    ring.set_corner_radius_all(18);
    ring.set_corner_detail(10);
    t.set_stylebox("focus", "LineEdit", &ring);
    t.set_font("font", "LineEdit", &fonts.display);
    t.set_color("font_color", "LineEdit", rgb(CREAM));
    t.set_color("font_placeholder_color", "LineEdit", rgb(LILAC).with_alpha(0.45));
    t.set_color("caret_color", "LineEdit", rgb(YELLOW));
    t.set_color("selection_color", "LineEdit", rgb(kit::BLUE).with_alpha(0.55));
    t.set_constant("caret_width", "LineEdit", 4);
    t
}
