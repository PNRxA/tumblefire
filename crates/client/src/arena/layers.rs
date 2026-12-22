//! Canvas items that brushes are uploaded to.

use super::brush::{Brush, fade, rgb};
use super::theme::INK;
use godot::builtin::{Color, Rid, Vector2};
use godot::classes::canvas_item_material::BlendMode;
use godot::classes::{CanvasItemMaterial, Font, RenderingServer, ThemeDb};
use godot::prelude::*;

/// One mesh on its own canvas item, below everything created after it.
pub struct Layer {
    item: Rid,
    /// Keeps it alive; the engine only gets its id.
    _material: Option<Gd<CanvasItemMaterial>>,
}

impl Layer {
    pub fn new(parent: Rid, order: i32) -> Self {
        let mut rs = RenderingServer::singleton();
        let item = rs.canvas_item_create();
        rs.canvas_item_set_parent(item, parent);
        rs.canvas_item_set_draw_index(item, order);
        Self { item, _material: None }
    }
    pub fn with_material(mut self, material: Gd<CanvasItemMaterial>) -> Self {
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

    /// Replaces the contents.
    pub fn show(&self, brush: &Brush) {
        let mut rs = RenderingServer::singleton();
        rs.canvas_item_clear(self.item);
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

pub fn additive() -> Gd<CanvasItemMaterial> {
    let mut m = CanvasItemMaterial::new_gd();
    m.set_blend_mode(BlendMode::ADD);
    m
}

/// Labels collected during a frame. Scale 1 is [`Text::SIZE`] pixels.
pub struct Text {
    font: Option<Gd<Font>>,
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

    pub fn new() -> Self {
        let font = try_load("res://assets/fonts/LilitaOne-Regular.ttf").ok();
        let font = font.or_else(|| ThemeDb::singleton().get_fallback_font());
        Self { font, labels: vec![] }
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
        let size = (scale * Self::SIZE).round() as i32;
        self.font.as_ref().map_or(0.0, |f| f.get_string_size_ex(text).font_size(size).done().x)
    }

    /// Draws and forgets the labels.
    pub fn show(&mut self, layer: &Layer) {
        let mut rs = RenderingServer::singleton();
        rs.canvas_item_clear(layer.item);
        let labels = std::mem::take(&mut self.labels);
        let Some(font) = &self.font else { return };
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
