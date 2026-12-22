//! Drawings that are kept as a picture, for what is made of many small things and changes little.

use super::*;
use godot::classes::canvas_item_material::BlendMode;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{CanvasItemMaterial, SubViewport};

const PER_SECOND: f32 = 10.0;

/// Like [`sketch`], but `f` only draws a few times a second, and the screen shows a picture of that
/// in between, as long as `shown` says so.
pub fn still(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    mut shown: impl FnMut() -> bool + 'static,
    mut f: impl FnMut(&mut Pen) + 'static,
) -> Gd<Control> {
    let mut stage = SubViewport::new_alloc();
    stage.set_disable_3d(true);
    stage.set_disable_input(true);
    stage.set_transparent_background(true);
    stage.set_update_mode(UpdateMode::DISABLED);
    stage.set_size_2d_override(Vector2i::new(r.size.x as i32, r.size.y as i32));
    stage.set_size_2d_override_stretch(true);
    let mut sheet = Control::new_alloc();
    sheet.set_size(r.size);
    stage.add_child(&sheet);
    let (canvas, fonts) = (sheet.clone().upcast::<CanvasItem>(), ctx.fonts.clone());
    sheet.signals().draw().connect(move || f(&mut Pen::new(canvas.clone(), fonts.clone())));

    let mut latest = None;
    let mut picture = stage.clone();
    let mut shows = sketch(ctx, parent, r, move |pen| {
        if !shown() {
            return;
        }
        // As sharp as the window, which may be larger or smaller than the design.
        let window = pen.canvas.get_viewport().map_or(1.0, |v| {
            let t = v.get_screen_transform();
            t.a.length().clamp(0.5, 3.0)
        });
        let size = Vector2i::new((r.size.x * window) as i32, (r.size.y * window) as i32);
        let take = Some(((time() * PER_SECOND) as i32, size));
        if latest != take {
            latest = take;
            if picture.get_size() != size {
                picture.set_size(size);
            }
            sheet.queue_redraw();
            picture.set_update_mode(UpdateMode::ONCE);
        }
        if let Some(texture) = picture.get_texture() {
            pen.texture(&texture.upcast(), Rect2::new(V2::ZERO, r.size));
        }
    });
    // What is painted on nothing has its opacity in its colours already.
    let mut blend = CanvasItemMaterial::new_gd();
    blend.set_blend_mode(BlendMode::PREMULT_ALPHA);
    shows.set_material(&blend);
    shows.add_child(&stage);
    shows
}
