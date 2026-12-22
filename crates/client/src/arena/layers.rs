//! Canvas items that brushes are uploaded to.

use super::brush::{Brush, Xf, fade, rgb};
use super::theme::INK;
use crate::style::fonts::{Fonts, Type, measure};
use godot::builtin::{Color, Rid, Vector2};
use godot::classes::canvas_item_material::BlendMode;
use godot::classes::{CanvasItemMaterial, Font, Material, RenderingServer, Texture2D};
use godot::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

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

    pub fn set_visible(&self, on: bool) {
        RenderingServer::singleton().canvas_item_set_visible(self.item, on);
    }

    /// Fills `r` with a shader that needs nothing but its material.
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

    /// Replaces the contents by parts of a picture, which the caller must keep.
    pub fn show_texture(
        &self,
        texture: &Gd<Texture2D>,
        points: &[Vector2],
        uvs: &[Vector2],
        indices: &[i32],
    ) {
        let mut rs = RenderingServer::singleton();
        rs.canvas_item_clear(self.item);
        if indices.is_empty() {
            return;
        }
        let white = PackedColorArray::from([Color::WHITE].as_slice());
        rs.canvas_item_add_triangle_array_ex(
            self.item,
            &PackedInt32Array::from(indices),
            &PackedVector2Array::from(points),
            &white,
        )
        .uvs(&PackedVector2Array::from(uvs))
        .texture(texture.get_rid())
        .done();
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

/// Things that move but seldom change: each keeps its mesh on a canvas item of its own, and what
/// the shader prints on it moves along.
pub struct Flock {
    root: Layer,
    material: Gd<Material>,
    items: BTreeMap<u32, Member>,
}

struct Member {
    layer: Layer,
    /// Says whether the mesh is still the right one.
    look: u32,
    shown: bool,
}

impl Flock {
    pub fn new(root: Layer, material: Gd<Material>) -> Self {
        Self { root, material, items: BTreeMap::new() }
    }
    /// Shows a mesh for this frame. `mesh` is only asked for if there was none with this `look`.
    pub fn show(&mut self, id: u32, look: u32, xf: &Xf, mesh: impl FnOnce(&Layer)) {
        let make = || Member {
            layer: Layer::new(self.root.rid(), id as i32).with_material(self.material.clone()),
            look: !look,
            shown: false,
        };
        let member = self.items.entry(id).or_insert_with(make);
        if member.look != look {
            member.look = look;
            mesh(&member.layer);
        }
        member.shown = true;
        member.layer.set_transform(xf.transform());
    }
    /// Removes what has not been shown since the last call.
    pub fn sweep(&mut self) {
        self.items.retain(|_, m| std::mem::take(&mut m.shown));
    }
    /// For another map: nothing looks the way it did.
    pub fn clear(&mut self) {
        self.items.clear();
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
