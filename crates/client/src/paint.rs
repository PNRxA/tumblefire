//! Flat placeholder graphics for a [`Frame`].

use crate::view::{Frame, PlayerView, View};
use godot::classes::{CanvasItem, Font};
use godot::global::HorizontalAlignment;
use godot::prelude::*;
use tumblefire_core::Vec2;
use tumblefire_core::protocol::*;

pub const PIXELS_PER_METRE: f32 = 60.0;
/// Base resolution; the arena's origin is in the middle.
pub const SCREEN: Vector2 = Vector2::new(1920.0, 1080.0);

pub fn to_screen(p: Vec2) -> Vector2 {
    Vector2::new(p.x, p.y) * PIXELS_PER_METRE + SCREEN / 2.0
}
pub fn to_world(p: Vector2) -> Vec2 {
    let p = (p - SCREEN / 2.0) / PIXELS_PER_METRE;
    Vec2 { x: p.x, y: p.y }
}

fn rgb(hex: u32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
}

struct Palette {
    sky: Color,
    ground: Color,
    edge: Color,
}

fn palette(theme: Theme) -> Palette {
    let (sky, ground, edge) = match theme {
        Theme::Dusk => (0x2b2440, 0x4d4270, 0x8d7cc0),
        Theme::Foundry => (0x2a1f1c, 0x55423a, 0xc07a4a),
        Theme::Glacier => (0x1d3344, 0x4b7d96, 0xbfe6f2),
        Theme::Meadow => (0x24402f, 0x4c7a4a, 0xa6d977),
        Theme::Neon => (0x14121f, 0x2c2850, 0x43e0d0),
        Theme::Desert => (0x4a3326, 0x93683f, 0xe8c07a),
    };
    Palette { sky: rgb(sky), ground: rgb(ground), edge: rgb(edge) }
}

/// Draws on a canvas item; only valid during its `_draw`.
pub struct Painter {
    pub canvas: Gd<CanvasItem>,
    pub font: Gd<Font>,
}

impl Painter {
    pub fn view(&mut self, view: &View, frame: &Frame) {
        let colors = palette(view.map.def.theme);
        self.canvas.draw_rect(Rect2::new(Vector2::ZERO, SCREEN), colors.sky);

        let map = &view.map.def;
        let t = view.map.time_at(frame.tick);
        let place = |motion: Option<MotionDef>, pos, rot| {
            motion.map_or((pos, rot), |m| m.pose(pos, rot, t))
        };
        for h in &map.hazards {
            let (pos, rot) = place(h.motion, h.pos, h.rot);
            self.shape(&h.shape, pos, rot, rgb(0xff4422), rgb(0xffaa33));
        }
        for s in &map.statics {
            let (pos, rot) = place(s.motion, s.pos, s.rot);
            self.shape(&s.shape, pos, rot, colors.ground, colors.edge);
        }
        for p in &map.bounce_pads {
            self.shape(&Shape::Box { half: p.half }, p.pos, p.rot, rgb(0x2ee6c0), Color::WHITE);
        }
        for p in &frame.props {
            let Some(def) = view.prop_defs.get(&p.state.id) else { continue };
            let color = match def.kind {
                PropKind::Crate | PropKind::Plank => rgb(0xb98a56),
                PropKind::Barrel | PropKind::ChainLink | PropKind::Spinner => rgb(0x8a93a6),
                PropKind::ExplosiveBarrel => rgb(0xd8433b),
                PropKind::Boulder => rgb(0x7a7069),
            };
            let color = color.darkened(0.5 * (1.0 - p.state.hp.get()) as f64);
            self.shape(&def.shape, p.pos, p.rot, color, color.darkened(0.4));
        }
        self.joints(view, frame);

        for b in &frame.bullets {
            let color = view.roster.get(&b.state.owner).map_or(Color::WHITE, player_color);
            let r = b.state.radius.get() * PIXELS_PER_METRE;
            let pos = to_screen(b.pos);
            let tail = b.pos + b.state.vel.get() * -0.02;
            let trail = color.with_alpha(0.4);
            self.canvas.draw_line_ex(to_screen(tail), pos, trail).width(r * 1.6).done();
            self.canvas.draw_circle(pos, r, color.lightened(0.6));
        }
        for p in frame.players.iter().filter(|p| p.state.alive()) {
            self.blob(view, p);
        }
    }

    fn blob(&mut self, view: &View, p: &PlayerView) {
        let Some(entry) = view.roster.get(&p.state.id) else { return };
        let color = player_color(entry);
        let pos = to_screen(p.pos);
        let r = p.state.radius.get() * PIXELS_PER_METRE;
        let aim = Vector2::from_angle(p.aim);

        // gun, body, a mark that shows rotation, eyes that look at the target
        self.canvas.draw_line_ex(pos, pos + aim * r * 1.5, rgb(0x15121f)).width(10.0).done();
        self.canvas.draw_circle(pos, r, color.darkened(0.45));
        self.canvas.draw_circle(pos, r - 4.0, color);
        let mark = pos + Vector2::from_angle(p.rot) * (r - 9.0);
        self.canvas.draw_circle(mark, 4.0, color.darkened(0.45));
        for side in [-0.5, 0.5] {
            let eye = pos + aim.rotated(side) * r * 0.55;
            self.canvas.draw_circle(eye, r * 0.22, Color::WHITE);
            self.canvas.draw_circle(eye + aim * r * 0.08, r * 0.11, Color::BLACK);
        }
        if p.state.flags.contains(PlayerFlags::SPAWN_SHIELD) {
            let shield = Color::WHITE.with_alpha(0.6);
            let circle = self.canvas.draw_circle_ex(pos, r + 6.0, shield);
            circle.filled(false).width(3.0).antialiased(true).done();
        }

        // health bar and name
        let (w, top) = (74.0, pos - Vector2::new(37.0, r + 22.0));
        let hp = p.state.hp as f32 / p.state.max_hp.max(1) as f32;
        self.canvas.draw_rect(Rect2::new(top, Vector2::new(w, 8.0)), Color::BLACK.with_alpha(0.5));
        self.canvas.draw_rect(Rect2::new(top, Vector2::new(w * hp, 8.0)), rgb(0x7be36b));
        let name_color = if p.state.id == view.you { rgb(0xffe08a) } else { Color::WHITE };
        self.text(&entry.name, pos - Vector2::new(0.0, r + 30.0), 20, name_color);
    }

    fn joints(&mut self, view: &View, frame: &Frame) {
        let anchor = |body: BodyRef, local: Vec2| match body {
            BodyRef::World => Some(local),
            BodyRef::Prop(i) => {
                let p = frame.props.iter().find(|p| p.state.id == i)?;
                Some(p.pos + local.rotated(p.rot))
            }
        };
        for j in &view.map.def.joints {
            let (Some(a), Some(b)) = (anchor(j.a, j.anchor_a), anchor(j.b, j.anchor_b)) else {
                continue;
            };
            if matches!(j.kind, JointKind::Rope { .. }) {
                self.canvas
                    .draw_line_ex(to_screen(a), to_screen(b), rgb(0xd9c7a0))
                    .width(4.0)
                    .done();
            }
            self.canvas.draw_circle(to_screen(b), 6.0, rgb(0xe8e2d0));
        }
    }

    #[allow(dead_code)] // superseded by `ui::hud`; delete
    fn hud(&mut self, view: &View) {
        let title =
            format!("{:?}  -  {}  -  room {}", view.phase.phase, view.map.def.name, view.room.code);
        self.text(&title, Vector2::new(SCREEN.x / 2.0, 34.0), 24, Color::WHITE.with_alpha(0.8));
        for (i, r) in view.roster.values().enumerate() {
            let line = format!("{}  {} / {}", r.name, r.kills, r.deaths);
            let at = Vector2::new(60.0, 40.0 + i as f32 * 28.0);
            self.canvas.draw_circle(at - Vector2::new(24.0, 7.0), 9.0, player_color(r));
            self.canvas
                .draw_string_ex(&self.font, at, &line)
                .font_size(20)
                .modulate(Color::WHITE)
                .done();
        }
    }

    #[allow(dead_code)] // superseded by `ui::pages`; delete
    /// Full-screen notice for when there is nothing else to show.
    pub fn message(&mut self, text: &str) {
        self.canvas.draw_rect(Rect2::new(Vector2::ZERO, SCREEN), rgb(0x2b2440));
        self.text(text, SCREEN / 2.0, 36, Color::WHITE);
    }

    /// Text centred horizontally on `at`.
    fn text(&mut self, text: &str, at: Vector2, size: i32, color: Color) {
        let width = 1200.0;
        self.canvas
            .draw_string_ex(&self.font, at - Vector2::new(width / 2.0, 0.0), text)
            .alignment(HorizontalAlignment::CENTER)
            .width(width)
            .font_size(size)
            .modulate(color)
            .done();
    }

    fn shape(&mut self, shape: &Shape, pos: Vec2, rot: f32, fill: Color, edge: Color) {
        let outline: Vec<Vec2> = match shape {
            Shape::Ball { radius } => {
                let r = radius * PIXELS_PER_METRE;
                self.canvas.draw_circle(to_screen(pos), r, edge);
                self.canvas.draw_circle(to_screen(pos), r - 3.0, fill);
                return;
            }
            Shape::Box { half: h } => [(-h.x, -h.y), (h.x, -h.y), (h.x, h.y), (-h.x, h.y)]
                .map(|(x, y)| Vec2 { x, y })
                .to_vec(),
            Shape::Poly { points } => points.clone(),
        };
        let mut points: PackedVector2Array =
            outline.iter().map(|p| to_screen(pos + p.rotated(rot))).collect();
        self.canvas.draw_colored_polygon(&points, fill);
        points.push(points[0]);
        self.canvas.draw_polyline_ex(&points, edge).width(3.0).antialiased(true).done();
    }
}

fn player_color(r: &RosterEntry) -> Color {
    rgb(PLAYER_COLORS[r.look.color as usize % PLAYER_COLORS.len()])
}
