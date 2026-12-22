//! Canvas items that brushes are uploaded to.

use super::brush::{Brush, fade, rgb};
use super::theme::INK;
use crate::style::fonts::{Fonts, Type, measure};
use godot::builtin::{Color, Rid, Vector2};
use godot::classes::canvas_item_material::BlendMode;
use godot::classes::{CanvasItemMaterial, Font, Material, RenderingServer, Texture2D};
use godot::prelude::*;
use std::cell::RefCell;

/// One mesh on its own canvas item, below everything created after it.
pub struct Layer {
    item: Rid,
    /// Keeps it alive; the engine only gets its id.
    _material: Option<Gd<Material>>,
    /// The same goes for those of [`Layer::letters`].
    fonts: RefCell<Vec<Gd<Font>>>,
}

impl Layer {
    pub fn new(parent: Rid, order: i32) -> Self {
        let mut rs = RenderingServer::singleton();
        let item = rs.canvas_item_create();
        rs.canvas_item_set_parent(item, parent);
        rs.canvas_item_set_draw_index(item, order);
        Self { item, _material: None, fonts: RefCell::default() }
    }
    pub fn with_material(mut self, material: Gd<Material>) -> Self {
        RenderingServer::singleton().canvas_item_set_material(self.item, material.get_rid());
        self._material = Some(material);
        self
    }
    pub fn rid(&self) -> Rid {
        self.item
    }
    pub fn set_transform(&self, t: Transform2D) {
        RenderingServer::singleton().canvas_item_set_transform(self.item, t);
    }

    /// Fills `r` with a shader that reads what is below it.
    pub fn filter(self, material: Gd<Material>, r: Rect2) -> Self {
        let mut rs = RenderingServer::singleton();
        rs.canvas_item_add_rect(self.item, r, Color::WHITE);
        self.with_material(material)
    }

    /// Shows a picture, which the caller must keep. [`Layer::show`] removes it.
    pub fn picture(self, texture: &Gd<Texture2D>, r: Rect2) -> Self {
        let mut rs = RenderingServer::singleton();
        rs.canvas_item_add_texture_rect(self.item, r, texture.get_rid());
        self
    }

    /// Adds words centred on `at`. [`Layer::show`] removes them.
    pub fn letters(
        &self,
        font: &Gd<Font>,
        text: &str,
        at: Vector2,
        rot: f32,
        size: f32,
        color: Color,
    ) {
        let t = Transform2D::from_angle_scale_skew_origin(rot, Vector2::ONE, 0.0, at);
        RenderingServer::singleton().canvas_item_add_set_transform(self.item, t);
        let from = Vector2::new(measure(font, text, size) * -0.5, size * 0.35);
        let px = size.round() as i32;
        font.draw_string_ex(self.item, from, text).font_size(px).modulate(color).done();
        self.fonts.borrow_mut().push(font.clone());
    }

    /// Replaces the contents.
    pub fn show(&self, brush: &Brush) {
        let mut rs = RenderingServer::singleton();
        rs.canvas_item_clear(self.item);
        self.fonts.borrow_mut().clear();
        if brush.indices.is_empty() {
            return;
        }
        rs.canvas_item_add_triangle_array(
            self.item,
            &PackedInt32Array::from(brush.indices.as_slice()),
            &PackedVector2Array::from(brush.points.as_slice()),
            &PackedColorArray::from(brush.colors.as_slice()),
        );
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        RenderingServer::singleton().free_rid(self.item);
    }
}

pub fn additive() -> Gd<Material> {
    let mut m = CanvasItemMaterial::new_gd();
    m.set_blend_mode(BlendMode::ADD);
    m.upcast()
}

/// Labels collected during a frame. Scale 1 is [`Text::SIZE`] pixels.
pub struct Text {
    font: Gd<Font>,
    labels: Vec<Label>,
}

struct Label {
    text: String,
    pos: Vector2,
    scale: f32,
    color: Color,
    outlined: bool,
}

impl Text {
    const SIZE: f32 = 40.0;

    pub fn new(fonts: &Fonts) -> Self {
        Self { font: fonts.get(Type::Stencil).clone(), labels: vec![] }
    }
    /// Outlined text, centred horizontally on `pos`, which is on the baseline.
    pub fn label(&mut self, text: &str, pos: Vector2, scale: f32, color: Color) {
        self.labels.push(Label { text: text.into(), pos, scale, color, outlined: true });
    }
    /// The same without an outline, for light backgrounds.
    pub fn plain(&mut self, text: &str, pos: Vector2, scale: f32, color: Color) {
        self.labels.push(Label { text: text.into(), pos, scale, color, outlined: false });
    }

    /// How wide a label will be.
    pub fn width(&self, text: &str, scale: f32) -> f32 {
        measure(&self.font, text, scale * Self::SIZE)
    }

    /// Draws and forgets the labels.
    pub fn show(&mut self, layer: &Layer) {
        let mut rs = RenderingServer::singleton();
        rs.canvas_item_clear(layer.item);
        let labels = std::mem::take(&mut self.labels);
        let font = &self.font;
        for l in labels {
            // Small text is rasterised at its own size, to be crisp; big text only pops up
            // briefly at changing sizes, so scale it.
            let (size, scale) =
                if l.scale < 0.6 { (l.scale * Self::SIZE, 1.0) } else { (Self::SIZE, l.scale) };
            let size = size.round() as i32;
            let width = font.get_string_size_ex(&l.text).font_size(size).done().x;
            let t =
                Transform2D::from_angle_scale_skew_origin(0.0, Vector2::ONE * scale, 0.0, l.pos);
            rs.canvas_item_add_set_transform(layer.item, t);
            let at = Vector2::new(-width / 2.0, 0.0);
            let line = fade(rgb(INK), l.color.a);
            if l.outlined {
                font.draw_string_outline_ex(layer.item, at, &l.text)
                    .font_size(size)
                    .size((size as f32 * 0.32) as i32)
                    .modulate(line)
                    .done();
            }
            font.draw_string_ex(layer.item, at, &l.text).font_size(size).modulate(l.color).done();
        }
    }
}
