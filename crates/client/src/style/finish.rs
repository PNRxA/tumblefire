//! Shaders, and the last pass over the whole picture.

use super::colors::{Site, brightness, chroma};
use crate::arena::brush::{hash, rgb};
use godot::builtin::PackedByteArray;
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::image::Format;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::{
    CanvasLayer, ColorRect, Control, Image, ImageTexture, Material, Node, Node2D, RenderingServer,
    Shader, ShaderMaterial, SubViewport, Texture2D,
};
use godot::prelude::*;
use std::cell::{Cell, RefCell};

// ---------------------------------------------------------------- materials

/// The files in `godot/assets/shaders/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// Reprints the scenery behind the arena as posters on a wall; see [`Billboard`].
    Billboard,
    /// The part of that which never moves; only for [`Baked`].
    Paste,
    /// Grain, ink and wear for terrain and props, by the colour of the vertices.
    Concrete,
    /// Dots, larger where the vertices are more opaque.
    Dots,
    /// The wall behind the menus; only for [`Baked`].
    Wall,
    /// Over everything, as long as the picture is clean...
    Grain,
    /// ... and while it is damaged.
    Finish,
}

thread_local! {
    static GRIT: RefCell<Option<Gd<Texture2D>>> = const { RefCell::new(None) };
    static CALM: Cell<bool> = const { Cell::new(false) };
}

/// "Reduce screen effects": no tape damage, no flicker, and grain that keeps still.
pub fn calm() -> bool {
    CALM.get()
}
pub fn set_calm(on: bool) {
    CALM.set(on);
}
/// Forgets what the engine must not find still in use when it shuts down.
pub fn release() {
    GRIT.take();
}

pub fn material(pass: Pass) -> Gd<ShaderMaterial> {
    let file = match pass {
        Pass::Billboard => "billboard",
        Pass::Paste => "paste",
        Pass::Concrete => "concrete",
        Pass::Dots => "dots",
        Pass::Wall => "wall",
        Pass::Grain => "grain",
        Pass::Finish => "finish",
    };
    let mut m = ShaderMaterial::new_gd();
    if let Ok(shader) = try_load::<Shader>(&format!("res://assets/shaders/{file}.gdshader")) {
        m.set_shader(&shader);
    }
    let grit = GRIT.with_borrow_mut(|g| g.get_or_insert_with(make_grit).clone());
    m.set_shader_parameter("grit", &grit.to_variant());
    m
}

/// A picture that a shader makes once, as most noise is too much work for every frame.
pub struct Baked {
    viewport: Gd<SubViewport>,
    material: Gd<ShaderMaterial>,
}

impl Baked {
    pub fn new(parent: &mut Gd<Node>, pass: Pass, w: i32, h: i32) -> Self {
        let material = material(pass);
        let mut viewport = SubViewport::new_alloc();
        viewport.set_size(Vector2i::new(w, h));
        viewport.set_disable_3d(true);
        viewport.set_transparent_background(true);
        viewport.set_update_mode(UpdateMode::ONCE);
        let mut sheet = ColorRect::new_alloc();
        sheet.set_size(Vector2::new(w as f32, h as f32));
        sheet.set_material(&material);
        viewport.add_child(&sheet);
        parent.add_child(&viewport);
        Self { viewport, material }
    }
    /// Makes it again, with the next frame.
    fn redo(&mut self) {
        self.viewport.set_update_mode(UpdateMode::ONCE);
    }
    pub fn texture(&self) -> Gd<Texture2D> {
        self.viewport.get_texture().expect("a viewport has one").upcast()
    }
}

/// The scenery, printed as posters on a wall. That happens in a picture of its own, only a few
/// times a second: nothing back there is in a hurry, and it saves half of the work of a frame.
pub struct Billboard {
    print: Gd<ShaderMaterial>,
    paste: Baked,
    stage: Gd<SubViewport>,
    holder: Gd<Node2D>,
    /// Number of the picture shown.
    take: Option<i32>,
}

/// What the billboard covers, a little more than the screen, as the picture shakes.
pub const BILLBOARD: Rect2 =
    Rect2::new(Vector2::new(-1040.0, -620.0), Vector2::new(2080.0, 1240.0));

impl Billboard {
    const PER_SECOND: f32 = 6.0;

    pub fn new(parent: &mut Gd<Node>) -> Self {
        let (w, h) = (BILLBOARD.size.x as i32, BILLBOARD.size.y as i32);
        let paste = Baked::new(parent, Pass::Paste, w, h * 2);
        let mut print = material(Pass::Billboard);
        print.set_shader_parameter("paste", &paste.texture().to_variant());
        let mut stage = SubViewport::new_alloc();
        stage.set_size(Vector2i::new(w, h));
        stage.set_disable_3d(true);
        stage.set_update_mode(UpdateMode::ONCE);
        let mut holder = Node2D::new_alloc();
        holder.set_position(-BILLBOARD.position);
        stage.add_child(&holder);
        parent.add_child(&stage);
        Self { print, paste, stage, holder, take: None }
    }
    /// What the scenery must be drawn on, and [`Billboard::material`] on top of it.
    pub fn canvas(&self) -> Rid {
        self.holder.get_canvas_item()
    }
    pub fn material(&self) -> Gd<Material> {
        self.print.clone().upcast()
    }
    /// The result, for [`BILLBOARD`].
    pub fn texture(&self) -> Gd<Texture2D> {
        self.stage.get_texture().expect("a viewport has one").upcast()
    }
    /// Takes another picture if it is time, and says so.
    pub fn update(&mut self, time: f32) -> bool {
        let take = Some((time * Self::PER_SECOND) as i32);
        let due = self.take != take;
        if due {
            self.take = take;
            self.stage.set_update_mode(UpdateMode::ONCE);
        }
        due
    }
    /// Tells it about the scenery that it gets: colours of the [`Site`], and between which two
    /// tones it was painted.
    pub fn paint(&mut self, seed: f32, s: &Site, dark: Color, lit: Color) {
        debug_assert!(chroma(rgb(s.paper)) < 0.4, "leave the colour to the players");
        let (lo, hi) = (brightness(dark) * 0.7, brightness(lit));
        for m in [&mut self.print, &mut self.paste.material] {
            let mut set = |name: &str, v: Variant| m.set_shader_parameter(name, &v);
            set("lo", lo.min(hi - 0.1).to_variant());
            set("hi", (hi * 1.05).to_variant());
            set("seed", seed.to_variant());
            for (name, hex) in
                [("paper", s.paper), ("ink", s.ink), ("tint", s.wall), ("lamp", s.lamp)]
            {
                set(name, rgb(hex).to_variant());
            }
        }
        self.paste.redo();
        self.take = None;
    }
}

/// Side of the noise texture, and how many of its pixels a unit of either noise takes.
const GRIT_SIZE: usize = 512;
const SMOOTH: usize = 8;
const COARSE: usize = 16;

/// Smooth noise that repeats, one lattice point every `cell` pixels.
fn noise(x: usize, y: usize, cell: usize, seed: u32) -> f32 {
    let n = GRIT_SIZE / cell;
    let at = |i: usize, j: usize| hash(((j % n * n + i % n) as u32).wrapping_add(seed));
    let (i, j) = (x / cell, y / cell);
    let ease = |k: usize| {
        let f = (k % cell) as f32 / cell as f32;
        f * f * (3.0 - 2.0 * f)
    };
    let (u, v) = (ease(x), ease(y));
    let row = |j| at(i, j) + (at(i + 1, j) - at(i, j)) * u;
    row(j) + (row(j + 1) - row(j)) * v
}

fn grit(x: usize, y: usize) -> [f32; 2] {
    let octaves =
        (0..4).map(|k| noise(x, y, COARSE >> k, 7000 * (k as u32 + 1)) * 0.5f32.powi(k + 1));
    [noise(x, y, SMOOTH, 1), octaves.sum()]
}

fn make_grit() -> Gd<Texture2D> {
    let mut bytes = Vec::with_capacity(GRIT_SIZE * GRIT_SIZE * 8);
    for y in 0..GRIT_SIZE {
        for x in 0..GRIT_SIZE {
            for v in grit(x, y) {
                bytes.extend(v.to_le_bytes());
            }
        }
    }
    let size = GRIT_SIZE as i32;
    let bytes = PackedByteArray::from(bytes);
    let mut image = Image::create_from_data(size, size, false, Format::RGF, &bytes)
        .expect("as many bytes as pixels");
    // Not every GPU can blend between pixels of full precision; eight bits show as steps.
    image.convert(Format::RGH);
    ImageTexture::create_from_image(&image).expect("a valid image").upcast()
}

// ---------------------------------------------------------------- damage

/// How badly the picture is damaged, 0..=1. Clean until something hits hard.
#[derive(Default)]
pub struct Damage {
    now: f32,
    time: f32,
}

impl Damage {
    /// `trauma` is that of the camera, `cut` whether another scene has just begun, and `doom` is
    /// sudden death. The shake setting has already scaled the first, and [`calm`] stops them all.
    pub fn update(&mut self, dt: f32, trauma: f32, cut: bool, doom: bool) -> f32 {
        self.time += dt;
        let hit = (trauma - 0.45).max(0.0);
        self.now = (self.now - dt * 2.2).max(hit).max(if cut { 0.8 } else { 0.0 });
        // Comes in fits, so that there is time to aim.
        let fit = if doom && (self.time * 0.45).fract() < 0.14 { 0.4 } else { 0.0 };
        self.now.max(fit)
    }
}

/// The last pass, on a canvas layer above everything else: grain over all of it, and below that,
/// while the picture is damaged, strips of it that have slipped. It is only read where they are, as
/// doing that everywhere costs as much as drawing the arena.
pub struct Finish {
    grain: Gd<ColorRect>,
    tape: Gd<Control>,
    /// Number of the latest set of strips.
    take: u32,
    damage: Damage,
    shown: Option<(f32, bool)>,
}

impl Finish {
    const LAYER: i32 = 90;

    pub fn new(parent: &mut Gd<Node>) -> Self {
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(Self::LAYER);
        parent.add_child(&layer);
        let mut add = |mut sheet: Gd<Control>, pass| {
            sheet.set_material(&material(pass));
            sheet.set_mouse_filter(MouseFilter::IGNORE);
            layer.add_child(&sheet);
            sheet.set_anchors_and_offsets_preset(LayoutPreset::FULL_RECT);
        };
        // This one draws nothing itself: a rectangle would, over everything.
        let mut tape = Control::new_alloc();
        add(tape.clone(), Pass::Finish);
        tape.set_visible(false);
        let grain = ColorRect::new_alloc();
        add(grain.clone().upcast(), Pass::Grain);
        Self { grain, tape, take: 0, damage: Damage::default(), shown: None }
    }

    /// See [`Damage::update`]. `keep` are parts of the height of the screen that stay in place.
    pub fn update(&mut self, dt: f32, trauma: f32, cut: bool, doom: bool, keep: &[(f32, f32)]) {
        let damage = self.damage.update(dt, trauma, cut, doom);
        let now = if calm() { (0.0, true) } else { (damage, false) };
        if self.shown != Some(now) {
            self.shown = Some(now);
            self.tape.set_visible(now.0 > 0.01);
            if let Some(m) = self.grain.get_material() {
                m.cast::<ShaderMaterial>().set_shader_parameter("calm", &now.1.to_variant());
            }
        }
        let take = (self.damage.time * 24.0) as u32;
        if now.0 > 0.01 && self.take != take {
            self.take = take;
            self.slip(now.0, keep);
        }
    }

    /// Chooses which strips slip, and how far.
    fn slip(&mut self, damage: f32, keep: &[(f32, f32)]) {
        let mut rs = RenderingServer::singleton();
        let item = self.tape.get_canvas_item();
        rs.canvas_item_clear(item);
        let size = self.tape.get_size();
        let kept = |y: f32, h: f32| keep.iter().any(|k| y < k.1 && y + h > k.0);
        for (y, h, far) in strips(damage, self.take).filter(|s| !kept(s.0, s.1)) {
            let r = Rect2::new(Vector2::new(0.0, y * size.y), Vector2::new(size.x, h * size.y));
            // Red: how far to the side. Green: how badly the colours have come apart.
            rs.canvas_item_add_rect(item, r, Color::from_rgb(far * 0.5 + 0.5, damage, 0.0));
        }
    }
}

/// Where the strips are, how tall, and how far they slip (-1..=1), top to bottom without overlap.
/// Names, health and buttons along the edges of the screen stay readable.
fn strips(damage: f32, take: u32) -> impl Iterator<Item = (f32, f32, f32)> {
    const PLACES: u32 = 9;
    let r = move |i: u32| hash(take.wrapping_mul(31).wrapping_add(i * 977));
    (0..PLACES).filter(move |&i| r(i) < 0.12 + 0.3 * damage).map(move |i| {
        let room = 0.72 / PLACES as f32;
        let h = room * (0.12 + 0.75 * r(i + 20) * (0.4 + 0.6 * damage));
        let y = 0.13 + room * i as f32 + (room - h) * r(i + 40);
        (y, h, (r(i + 60) * 2.0 - 1.0) * damage)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_worth_it_damages_the_picture() {
        let mut d = Damage::default();
        assert_eq!(d.update(0.016, 0.35, false, false), 0.0);
        assert!(d.update(0.016, 1.0, false, false) > 0.5);
        for _ in 0..60 {
            d.update(0.016, 0.0, false, false);
        }
        assert_eq!(d.update(0.016, 0.0, false, false), 0.0);
        assert!(d.update(0.016, 0.0, true, false) > 0.7);
    }

    #[test]
    fn little_of_the_picture_slips_at_a_time() {
        for take in 0..500 {
            let mut end = 0.12;
            for (y, h, far) in strips(1.0, take) {
                assert!(y >= end && y + h < 0.86 && h > 0.0 && far.abs() <= 1.0);
                end = y + h;
            }
        }
        let all: f32 = (0..500).flat_map(|t| strips(1.0, t)).map(|(_, h, _)| h).sum();
        assert!((0.05..0.3).contains(&(all / 500.0)), "{all}");
    }

    #[test]
    fn sudden_death_leaves_time_to_aim() {
        let mut d = Damage::default();
        let bad = (0..1000).filter(|_| d.update(0.02, 0.0, false, true) > 0.0).count();
        assert!((80..220).contains(&bad), "{bad}");
    }

    #[test]
    fn grit_repeats_without_seams() {
        for k in 0..64 {
            let (a, b) = (grit(GRIT_SIZE - 1, k * 8), grit(0, k * 8));
            assert!((a[0] - b[0]).abs() < 0.2 && (a[1] - b[1]).abs() < 0.35);
            assert!(a.iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }
}
