//! Building blocks: colours, a drawing helper, and the custom-drawn controls everything is made
//! of. Controls are ordinary Godot nodes (so focus, gamepad navigation and text input work) that
//! are drawn by Rust closures attached to their `draw` signal.
//!
//! What they are printed on is in [`sheets`]; the colours are those of [`crate::style::colors`].

use super::{Action, Ctx};
use crate::arena::brush::Brush;
pub use crate::style::fonts::Fonts;
use crate::style::fonts::{TITLE_FROM, Type};
use godot::classes::control::{FocusMode, MouseFilter};
use godot::classes::text_server::JustificationFlag;
use godot::classes::{
    Button, CanvasItem, Control, Font, HSlider, ImageTexture, LineEdit, Node, RenderingServer,
    Texture2D, base_button,
};
use godot::global::HorizontalAlignment;
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

mod sheets;
mod still;
pub use sheets::{Hold, Touch};
pub use still::still;

pub type V2 = Vector2;
pub const fn v2(x: f32, y: f32) -> V2 {
    Vector2::new(x, y)
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect2 {
    Rect2::new(v2(x, y), v2(w, h))
}

/// The screen is always this big; Godot scales the result to the window.
pub const W: f32 = 1920.0;
pub const H: f32 = 1080.0;

pub fn rgb(hex: u32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
}
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    a.lerp(b, t as f64)
}

pub use crate::style::colors::{
    BAD, BAD_ON_PAPER, BLUE, GOOD, GOOD_ON_PAPER, GREEN, GREY, INK, NIGHT, ORANGE, PANEL, PAPER,
    PAPER_EDGE, PAPER_WHITE, QUIET, RED, YELLOW,
};
/// A step brighter than [`PANEL`]: borders, and what is under the mouse.
pub const PANEL_HI: u32 = 0x4c4745;
/// The plate of buttons that are neither good, bad nor important.
pub const PLAIN: u32 = 0x655f59;
/// ... of those that start or confirm something.
pub const GO: u32 = 0x3a9a34;
/// ... and of those about looks and collections.
pub const VIOLET: u32 = 0x8a4fd8;
/// Something that is off, empty or not there yet.
pub const DIM: u32 = 0x5a5450;
/// The row of the local player.
pub const OWN_ROW: u32 = 0x4a3a12;
/// Between the game and what is on top of it.
pub const SHADE: u32 = 0x0d0b0c;

// ---------------------------------------------------------------- time

thread_local! {
    static TIME: Cell<f64> = const { Cell::new(0.0) };
    static DT: Cell<f32> = const { Cell::new(0.0) };
    static NAV: Cell<bool> = const { Cell::new(false) };
}

/// Called once per frame, before anything is drawn.
pub fn tick(dt: f64) {
    TIME.set(TIME.get() + dt);
    DT.set((dt as f32).min(0.1));
}
pub fn time() -> f32 {
    TIME.get() as f32
}
pub fn dt() -> f32 {
    DT.get()
}
/// Whether keyboard or gamepad (rather than the mouse) is steering the interface.
pub fn set_nav(on: bool) {
    NAV.set(on);
}
pub fn nav() -> bool {
    NAV.get()
}
/// Moves `value` towards `target`, quickly but smoothly; call once per frame.
pub fn ease_to(value: &mut f32, target: f32, speed: f32) {
    *value += (target - *value) * (1.0 - (-DT.get() * speed).exp());
}

pub fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}
pub fn smooth(t: f32) -> f32 {
    let t = clamp01(t);
    t * t * (3.0 - 2.0 * t)
}
/// 0 to 1, overshooting a little at the end.
pub fn back_out(t: f32) -> f32 {
    let t = clamp01(t) - 1.0;
    1.0 + 2.7 * t * t * t + 1.7 * t * t
}
/// Cheap repeatable noise in 0..1.
pub fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x2c1b_3c6d);
    x = (x ^ (x >> 12)).wrapping_mul(0x297a_2d39);
    ((x ^ (x >> 15)) & 0xffff) as f32 / 65536.0
}

// ---------------------------------------------------------------- fonts and drawing

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// For titles, buttons and numbers. [`Type::Title`] when it is large, else [`Type::Stencil`].
    Display,
    /// [`Type::Stencil`] at any size, where dirt would get in the way.
    Stencil,
    /// For anything longer than a few words.
    Body,
    /// The logo.
    Logo,
    /// Tags on walls.
    Wall,
}

#[derive(Clone, Copy)]
pub struct Text {
    pub face: Face,
    pub size: f32,
    pub color: Color,
    /// 0 = starts at the position, 0.5 = centred on it, 1 = ends there.
    pub align: f32,
    pub outline: f32,
    pub outline_color: Color,
}

pub fn display(size: f32, color: Color) -> Text {
    let outline_color = rgb(INK);
    Text { face: Face::Display, size, color, align: 0.5, outline: 0.0, outline_color }
}
pub fn body(size: f32, color: Color) -> Text {
    Text { face: Face::Body, ..display(size, color) }
}
/// Numbers and names that must stay sharp however large they are.
pub fn stencil(size: f32, color: Color) -> Text {
    Text { face: Face::Stencil, ..display(size, color) }
}
impl Text {
    /// For text straight on a wall.
    pub fn on_wall(self) -> Self {
        Self { color: rgb(PAPER_WHITE), outline_color: rgb(INK), ..self }.outline(9.0)
    }
    pub fn left(self) -> Self {
        Self { align: 0.0, ..self }
    }
    pub fn right(self) -> Self {
        Self { align: 1.0, ..self }
    }
    pub fn outline(self, width: f32) -> Self {
        Self { outline: width, ..self }
    }
    pub fn outline_color(self, outline_color: Color) -> Self {
        Self { outline_color, ..self }
    }
}

/// See [`Pen::cached`].
struct Mesh {
    points: PackedVector2Array,
    colors: PackedColorArray,
    indices: PackedInt32Array,
    /// By [`Mesh::clock`].
    used: Cell<u32>,
}

#[derive(Default)]
struct Meshes {
    all: HashMap<String, Rc<Mesh>>,
    clock: u32,
    key: String,
}

thread_local! {
    static MESHES: RefCell<Meshes> = RefCell::default();
}

/// Forgets what cannot be dropped any more once the engine has shut down.
pub fn release() {
    MESHES.take();
}

impl Mesh {
    /// Things that change their size every frame must not fill the memory.
    const KEPT: usize = 600;

    fn find(key: &impl std::fmt::Debug, paint: impl FnOnce(&mut Brush)) -> Rc<Self> {
        MESHES.with_borrow_mut(|m| {
            m.clock += 1;
            m.key.clear();
            let _ = write!(m.key, "{key:?}");
            if let Some(mesh) = m.all.get(&m.key) {
                mesh.used.set(m.clock);
                return mesh.clone();
            }
            if m.all.len() >= Self::KEPT {
                let mut ages: Vec<u32> = m.all.values().map(|x| x.used.get()).collect();
                let middle = *ages.select_nth_unstable(Self::KEPT / 2).1;
                m.all.retain(|_, x| x.used.get() > middle);
            }
            let mut b = Brush::default();
            paint(&mut b);
            let mesh = Rc::new(Self {
                points: b.points.as_slice().into(),
                colors: b.colors.as_slice().into(),
                indices: b.indices.as_slice().into(),
                used: Cell::new(m.clock),
            });
            m.all.insert(m.key.clone(), mesh.clone());
            mesh
        })
    }
}

/// Draws on a canvas item; only valid during its `draw` signal.
pub struct Pen {
    canvas: Gd<CanvasItem>,
    pub fonts: Fonts,
    /// Multiplies the opacity of everything.
    pub alpha: f32,
    transform: Transform2D,
    /// Sums up everything drawn, for those who want to know whether it is the same as before.
    sum: Option<DefaultHasher>,
}

/// Bits of what goes into [`Pen::sum`].
fn bits<const N: usize>(numbers: [f32; N]) -> [u32; N] {
    numbers.map(f32::to_bits)
}
fn tint(c: Color) -> [u32; 4] {
    bits([c.r, c.g, c.b, c.a])
}
fn frame(r: Rect2) -> [u32; 4] {
    bits([r.position.x, r.position.y, r.size.x, r.size.y])
}

impl Pen {
    pub fn new(canvas: Gd<CanvasItem>, fonts: Fonts) -> Self {
        Self { canvas, fonts, alpha: 1.0, transform: Transform2D::IDENTITY, sum: None }
    }
    /// ... that can tell with [`Pen::sum`] what it has drawn.
    fn summing(canvas: Gd<CanvasItem>, fonts: Fonts) -> Self {
        Self { sum: Some(DefaultHasher::new()), ..Self::new(canvas, fonts) }
    }
    /// The same if everything drawn is the same.
    fn sum(&self) -> Option<u64> {
        self.sum.as_ref().map(Hasher::finish)
    }
    /// Everything that draws has to say what, with all that it depends on.
    fn add_up(&mut self, what: impl Hash) {
        if let Some(sum) = &mut self.sum {
            what.hash(sum);
        }
    }
    fn add_up_place(&mut self) {
        let t = self.transform;
        self.add_up(bits([t.a.x, t.a.y, t.b.x, t.b.y, t.origin.x, t.origin.y]));
    }

    /// Where the mouse is, relative to the control being drawn.
    pub fn mouse(&self) -> V2 {
        self.canvas.get_local_mouse_position()
    }

    /// Draws with the origin moved to `pos`, rotated and scaled.
    pub fn at(&mut self, pos: V2, rotation: f32, scale: V2, f: impl FnOnce(&mut Self)) {
        let before = self.transform;
        // A scale of zero has no inverse, which upsets the renderer.
        let safe = |s: f32| if s.abs() < 0.001 { 0.001 } else { s };
        let scale = v2(safe(scale.x), safe(scale.y));
        let local = Transform2D::from_angle_scale_skew_origin(rotation, scale, 0.0, pos);
        self.transform = before * local;
        self.canvas.draw_set_transform_matrix(self.transform);
        self.add_up_place();
        f(self);
        self.transform = before;
        self.add_up_place();
        self.canvas.draw_set_transform_matrix(before);
    }
    pub fn faded(&mut self, alpha: f32, f: impl FnOnce(&mut Self)) {
        let before = self.alpha;
        self.alpha *= clamp01(alpha);
        if self.alpha > 0.004 {
            f(self);
        }
        self.alpha = before;
    }
    fn a(&self, c: Color) -> Color {
        c.with_alpha(c.a * self.alpha)
    }

    /// By how much things are enlarged at the moment.
    pub fn scale(&self) -> f32 {
        self.transform.a.length().max(0.01)
    }
    /// Something painted with the arena's brush.
    pub fn mesh(&mut self, brush: &Brush) {
        if brush.indices.is_empty() {
            return;
        }
        if self.sum.is_some() {
            self.add_up((&brush.indices, bits([self.alpha])));
            brush.points.iter().for_each(|p| self.add_up(bits([p.x, p.y])));
            brush.colors.iter().for_each(|&c| self.add_up(tint(c)));
        }
        let colors: PackedColorArray = brush.colors.iter().map(|&c| self.a(c)).collect();
        RenderingServer::singleton().canvas_item_add_triangle_array(
            self.canvas.get_canvas_item(),
            &PackedInt32Array::from(brush.indices.as_slice()),
            &PackedVector2Array::from(brush.points.as_slice()),
            &colors,
        );
    }
    /// A picture that is painted once and kept: `key` must tell everything that `paint` depends
    /// on. It is painted around the origin and appears at `at`.
    pub fn cached(&mut self, key: &impl std::fmt::Debug, at: V2, paint: impl FnOnce(&mut Brush)) {
        if self.sum.is_some() {
            self.add_up((format!("{key:?}"), bits([self.alpha])));
        }
        let mesh = Mesh::find(key, paint);
        if mesh.indices.is_empty() || self.alpha < 0.004 {
            return;
        }
        let colors = if self.alpha > 0.996 {
            mesh.colors.clone()
        } else {
            mesh.colors.as_slice().iter().map(|&c| self.a(c)).collect()
        };
        let item = self.canvas.get_canvas_item();
        self.at(at, 0.0, V2::ONE, |_| {
            RenderingServer::singleton().canvas_item_add_triangle_array(
                item,
                &mesh.indices,
                &mesh.points,
                &colors,
            );
        });
    }
    pub fn texture(&mut self, texture: &Gd<Texture2D>, r: Rect2) {
        self.add_up((texture.get_rid().to_u64(), frame(r), bits([self.alpha])));
        let tint = self.a(Color::WHITE);
        self.canvas.draw_texture_rect_ex(texture, r, false).modulate(tint).done();
    }

    pub fn fill(&mut self, r: Rect2, color: Color) {
        self.add_up((1, frame(r), tint(self.a(color))));
        let c = self.a(color);
        self.canvas.draw_rect(r, c);
    }
    pub fn round(&mut self, r: Rect2, radius: f32, color: Color) {
        self.boxed(r, radius, Some(color), None, None);
    }
    pub fn round_line(&mut self, r: Rect2, radius: f32, width: f32, color: Color) {
        self.boxed(r, radius, None, Some((width, color)), None);
    }
    /// A scrap of paper with optional fill, border (inside the edge) and shadow (size, offset).
    /// Small ones are cut straight, larger ones are torn; there are no round corners, whatever
    /// `radius` says.
    pub fn boxed(
        &mut self,
        r: Rect2,
        _radius: f32,
        fill: Option<Color>,
        border: Option<(f32, Color)>,
        shadow: Option<(f32, V2, Color)>,
    ) {
        if let Some((_, offset, c)) = shadow {
            let by = offset.y * 0.6;
            self.sheet(Rect2::new(r.position + v2(by * 0.75, by), r.size), Some(c), None);
        }
        self.sheet(r, fill, border);
    }

    pub fn circle(&mut self, p: V2, r: f32, color: Color) {
        self.add_up((2, bits([p.x, p.y, r]), tint(self.a(color))));
        let c = self.a(color);
        self.canvas.draw_circle_ex(p, r, c).antialiased(true).done();
    }
    pub fn ring(&mut self, p: V2, r: f32, width: f32, color: Color) {
        self.add_up((3, bits([p.x, p.y, r, width]), tint(self.a(color))));
        let c = self.a(color);
        let circle = self.canvas.draw_circle_ex(p, r, c);
        circle.filled(false).width(width).antialiased(true).done();
    }
    pub fn arc(&mut self, p: V2, r: f32, from: f32, to: f32, width: f32, color: Color) {
        self.add_up((4, bits([p.x, p.y, r, from, to, width]), tint(self.a(color))));
        let c = self.a(color);
        let n = ((to - from).abs() / TAU * 64.0).ceil().max(6.0) as i32;
        self.canvas.draw_arc_ex(p, r, from, to, n, c).width(width).antialiased(true).done();
    }
    pub fn ellipse(&mut self, p: V2, r: V2, color: Color) {
        let points: Vec<V2> =
            (0..32).map(|i| p + V2::from_angle(i as f32 / 32.0 * TAU) * r).collect();
        self.poly(&points, color);
    }
    /// With round ends.
    pub fn line(&mut self, a: V2, b: V2, width: f32, color: Color) {
        self.add_up((5, bits([a.x, a.y, b.x, b.y, width]), tint(self.a(color))));
        let c = self.a(color);
        self.canvas.draw_line_ex(a, b, c).width(width).antialiased(true).done();
        if width > 4.0 && c.a > 0.99 {
            self.circle(a, width / 2.0, color);
            self.circle(b, width / 2.0, color);
        }
    }
    pub fn path(&mut self, points: &[V2], width: f32, color: Color) {
        points.iter().for_each(|p| self.add_up(bits([p.x, p.y])));
        self.add_up((6, bits([width]), tint(self.a(color))));
        let c = self.a(color);
        let points: PackedVector2Array = points.iter().copied().collect();
        self.canvas.draw_polyline_ex(&points, c).width(width).antialiased(true).done();
        if width > 4.0 && c.a > 0.99 {
            for p in points.as_slice() {
                self.circle(*p, width / 2.0, color);
            }
        }
    }
    /// Filled polygon with an outline of `width` around it.
    pub fn poly_outlined(&mut self, points: &[V2], color: Color, width: f32, line: Color) {
        let mut closed = points.to_vec();
        closed.push(points[0]);
        self.path(&closed, width * 2.0, line);
        self.poly(points, color);
    }
    /// Filled polygon with smooth edges.
    pub fn poly(&mut self, points: &[V2], color: Color) {
        points.iter().for_each(|p| self.add_up(bits([p.x, p.y])));
        self.add_up((7, tint(self.a(color))));
        let c = self.a(color);
        // The engine does not fill outlines that come back to the first point by themselves.
        let points = match points {
            [first, rest @ .., last] if !rest.is_empty() && first.distance_to(*last) < 0.01 => {
                &points[..=rest.len()]
            }
            _ => points,
        };
        // Nothing to fill, for example at the start of something that grows from nothing.
        if points.len() < 3 {
            return;
        }
        let mut points: PackedVector2Array = points.iter().copied().collect();
        self.canvas.draw_colored_polygon(&points, c);
        if c.a > 0.99 {
            points.push(points[0]);
            self.canvas.draw_polyline_ex(&points, c).width(1.0).antialiased(true).done();
        }
    }
    fn font(&self, style: Text) -> &Gd<Font> {
        self.fonts.get(match style.face {
            Face::Display if style.size >= TITLE_FROM => Type::Title,
            Face::Display | Face::Stencil => Type::Stencil,
            Face::Body => Type::Read,
            Face::Logo => Type::Logo,
            Face::Wall => Type::Wall,
        })
    }
    pub fn width(&self, text: &str, style: Text) -> f32 {
        let font = self.font(style);
        font.get_string_size_ex(text)
            .font_size(style.size.round() as i32)
            .justification_flags(JustificationFlag::NONE)
            .done()
            .x
    }
    /// One line; `at.y` is the middle of the capital letters.
    pub fn text(&mut self, text: &str, at: V2, style: Text) {
        if text.is_empty() {
            return;
        }
        self.add_up((text, bits([at.x, at.y, style.size, style.align, style.outline])));
        self.add_up((
            tint(self.a(style.color)),
            tint(self.a(style.outline_color)),
            style.face as u8,
        ));
        let font = self.font(style).clone();
        let size = style.size.round() as i32;
        let x = if style.align == 0.0 { 0.0 } else { self.width(text, style) * style.align };
        let baseline = v2(at.x - x, at.y + style.size * 0.35);
        if style.outline > 0.0 {
            self.canvas
                .draw_string_outline_ex(&font, baseline, text)
                .font_size(size)
                .size((style.outline * 2.0) as i32)
                .modulate(self.a(style.outline_color))
                .done();
        }
        self.canvas
            .draw_string_ex(&font, baseline, text)
            .alignment(HorizontalAlignment::LEFT)
            .font_size(size)
            .modulate(self.a(style.color))
            .done();
    }
    /// Like [`Pen::text`], shrunk if needed to be at most `max` wide.
    pub fn text_fit(&mut self, text: &str, at: V2, max: f32, style: Text) {
        let mut style = style;
        // Twice, as a small size may mean another typeface.
        for _ in 0..2 {
            let w = self.width(text, style);
            if w > max {
                style.size = (style.size * max / w).floor().max(1.0);
            }
        }
        self.text(text, at, style);
    }
    pub fn wrap(&self, text: &str, max: f32, style: Text) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let line = lines.last_mut().expect("never empty");
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && self.width(&longer, style) > max {
                lines.push(word.into());
            } else {
                *line = longer;
            }
        }
        lines
    }
    /// Several lines centred vertically on `at`.
    pub fn paragraph(&mut self, text: &str, at: V2, max: f32, style: Text) {
        let lines = self.wrap(text, max, style);
        let step = style.size * 1.25;
        let top = at.y - step * (lines.len() - 1) as f32 / 2.0;
        for (i, line) in lines.iter().enumerate() {
            self.text(line, v2(at.x, top + step * i as f32), style);
        }
    }

    pub fn image(&mut self, texture: &Gd<ImageTexture>, r: Rect2) {
        self.add_up((texture.get_rid().to_u64(), frame(r), bits([self.alpha])));
        let c = self.a(Color::WHITE);
        self.canvas.draw_texture_rect_ex(texture, r, false).modulate(c).done();
    }
}

// ---------------------------------------------------------------- controls

/// Adds a control at a fixed place.
pub fn place<T: Inherits<Control> + Inherits<Node>>(parent: &Gd<Control>, node: &Gd<T>, r: Rect2) {
    let mut control: Gd<Control> = node.clone().upcast();
    let mut parent = parent.clone();
    parent.add_child(&control);
    control.set_position(r.position);
    control.set_size(r.size);
}

/// A container covering the screen that lets clicks through.
pub fn layer(parent: &Gd<Control>) -> Gd<Control> {
    let mut c = Control::new_alloc();
    c.set_mouse_filter(MouseFilter::IGNORE);
    place(parent, &c, rect(0.0, 0.0, W, H));
    c
}

/// Attaches a drawing closure. It runs every frame while the control is visible, with the
/// origin at the control's top left.
pub fn drawn<T>(ctx: &Ctx, node: &Gd<T>, mut f: impl FnMut(&mut Pen) + 'static)
where
    T: Inherits<Control> + Inherits<CanvasItem>,
{
    let control: Gd<Control> = node.clone().upcast();
    let canvas: Gd<CanvasItem> = node.clone().upcast();
    let fonts = ctx.fonts.clone();
    control.signals().draw().connect(move || {
        f(&mut Pen::new(canvas.clone(), fonts.clone()));
    });
    ctx.animated.borrow_mut().push(control);
}

/// A picture without interaction.
pub fn sketch(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    f: impl FnMut(&mut Pen) + 'static,
) -> Gd<Control> {
    let mut c = Control::new_alloc();
    c.set_mouse_filter(MouseFilter::IGNORE);
    place(parent, &c, r);
    drawn(ctx, &c, f);
    c
}

/// A button without looks of its own, with the interface's sounds.
pub fn bare_button(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    sounds: (&'static str, &'static str),
    mut on_press: impl FnMut() + 'static,
) -> Gd<Button> {
    let mut b = Button::new_alloc();
    b.set_flat(true);
    b.set_focus_mode(FocusMode::ALL);
    b.set_action_mode(base_button::ActionMode::PRESS);
    place(parent, &b, r);
    let c = ctx.clone();
    b.signals().pressed().connect(move || {
        c.act(Action::Sound(sounds.1));
        on_press();
    });
    let c = ctx.clone();
    b.signals().mouse_entered().connect(move || c.act(Action::Sound(sounds.0)));
    let c = ctx.clone();
    b.signals().focus_entered().connect(move || {
        if nav() {
            c.act(Action::Sound(sounds.0));
        }
    });
    b
}

/// Whether to draw the control as selected with keyboard or gamepad.
pub fn focused(b: &Gd<Button>) -> bool {
    nav() && b.has_focus()
}

/// A printed button. Labels are always in capitals.
pub fn button(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    label: &str,
    color: u32,
    on_press: impl FnMut() + 'static,
) -> Gd<Button> {
    let label = label.to_uppercase();
    button_with(ctx, parent, r, color, on_press, move |pen, size| {
        pen.text_fit(&label, size / 2.0, size.x - 40.0, label_style(size.y * 0.42));
    })
}

/// Lettering on the plate of a button.
pub fn label_style(size: f32) -> Text {
    let style = display(size, rgb(PAPER_WHITE));
    // Outlines fill the dirt of the largest letters.
    if size < TITLE_FROM { style.outline(2.5) } else { style }
}

/// A printed button with arbitrary contents.
pub fn button_with(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    color: u32,
    on_press: impl FnMut() + 'static,
    mut face: impl FnMut(&mut Pen, V2) + 'static,
) -> Gd<Button> {
    let sound = if color == GREY { "ui_back" } else { "ui_click" };
    let b = bare_button(ctx, parent, r, ("ui_hover", sound), on_press);
    let me = b.clone();
    let (mut hover, mut press) = (0.0f32, 0.0f32);
    drawn(ctx, &b, move |pen| {
        let size = me.get_size();
        let hot = me.is_hovered() || focused(&me);
        ease_to(&mut hover, hot as u8 as f32, 18.0);
        // Presses are often shorter than a frame: jump there, and come back slowly.
        if me.is_pressed() {
            press = 1.0;
        } else {
            ease_to(&mut press, 0.0, 14.0);
        }
        let color = if me.is_disabled() { GREY } else { color };
        let grow = 1.0 + 0.02 * hover;
        pen.at(size / 2.0, 0.0, v2(grow, grow), |pen| {
            let touch = Touch { hover, press, focused: focused(&me) };
            let at = pen.button_face(size, rgb(color), touch);
            pen.at(at - size / 2.0, 0.0, V2::ONE, |pen| face(pen, size));
        });
    });
    b
}

/// 0..=1 slider. `value` reads the current value, `set` gets changes.
pub fn slider(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    initial: f32,
    color: u32,
    mut set: impl FnMut(f32) + 'static,
) -> Gd<HSlider> {
    let mut s = HSlider::new_alloc();
    s.set_min(0.0);
    s.set_max(1.0);
    s.set_step(0.05);
    s.set_value(initial as f64);
    s.set_focus_mode(FocusMode::ALL);
    place(parent, &s, r);
    let c = ctx.clone();
    s.signals().value_changed().connect(move |v| {
        c.act(Action::Sound("ui_hover"));
        set(v as f32);
    });
    let me = s.clone();
    let mut shown = initial;
    drawn(ctx, &s, move |pen| {
        let size = me.get_size();
        let focus = nav() && me.has_focus();
        ease_to(&mut shown, me.get_value() as f32, 30.0);
        let (y, knob) = (size.y / 2.0, 11.0);
        let x = knob + shown * (size.x - 2.0 * knob);
        let track = rect(0.0, y - 9.0, size.x, 18.0);
        pen.progress(track, x / size.x, rgb(color), 1);
        if focus {
            pen.focus_ring(track.grow(8.0));
        }
        // A scrap of paper with a line on it.
        pen.fill(rect(x - knob + 3.0, y - 17.0, knob * 2.0, 40.0), rgb(INK));
        pen.fill(rect(x - knob, y - 20.0, knob * 2.0, 40.0), rgb(INK));
        pen.fill(rect(x - knob + 3.0, y - 17.0, knob * 2.0 - 6.0, 34.0), rgb(PAPER));
        pen.fill(rect(x - 1.5, y - 10.0, 3.0, 20.0), rgb(INK));
    });
    s
}

/// On/off switch.
pub fn toggle(
    ctx: &Ctx,
    parent: &Gd<Control>,
    r: Rect2,
    initial: bool,
    mut set: impl FnMut(bool) + 'static,
) -> Gd<Button> {
    let state = Rc::new(Cell::new(initial));
    let flip = state.clone();
    let b = bare_button(ctx, parent, r, ("ui_hover", "ui_click"), move || {
        flip.set(!flip.get());
        set(flip.get());
    });
    let me = b.clone();
    let mut shown = initial as u8 as f32;
    drawn(ctx, &b, move |pen| {
        let size = me.get_size();
        ease_to(&mut shown, state.get() as u8 as f32, 18.0);
        let all = Rect2::new(V2::ZERO, size);
        if focused(&me) {
            pen.focus_ring(all.grow(4.0));
        } else if me.is_hovered() {
            pen.fill(all.grow(6.0), rgb(YELLOW));
        }
        pen.switch(all, shown, me.is_disabled());
    });
    b
}

/// Single-line text field; its looks come from the theme.
pub fn line_edit(
    parent: &Gd<Control>,
    r: Rect2,
    text: &str,
    max_chars: usize,
    size: i32,
) -> Gd<LineEdit> {
    let mut e = LineEdit::new_alloc();
    e.set_text(text);
    e.set_max_length(max_chars as i32);
    e.set_horizontal_alignment(HorizontalAlignment::CENTER);
    e.add_theme_font_size_override("font_size", size);
    e.set_context_menu_enabled(false);
    e.set_select_all_on_focus(true);
    place(parent, &e, r);
    e
}
