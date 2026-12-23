//! What is drawn on top of the map while editing: grid, selection, handles, and things that
//! cannot be seen in a game.

use super::desk::Desk;
use super::model::{self, Item, Selection};
use super::signs::sign;
use super::tools::{Editor, Handle, Tool};
use crate::arena::edit::Camera;
use crate::arena::elements::plate_color;
use crate::ui::blob::{Pose, blob};
use crate::ui::kit::*;
use godot::prelude::*;
use std::f32::consts::{PI, TAU};
use tumblefire_core::Vec2;
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;

const NIGHTLY: u32 = INK;

pub fn draw(desk: &mut Desk, pen: &mut Pen) {
    let cam = desk.stage.camera;
    let running = desk.stage.running();
    let ed = &desk.ed;
    surround(pen, ed.map(), cam);
    if running {
        spawns(pen, ed.map(), cam, 0.35);
        return;
    }
    if ed.snap {
        grid(pen, ed, cam);
    }
    if ed.mirror {
        mirror_line(pen, ed.map(), cam);
    }
    paths(pen, ed, cam);
    wires(pen, ed, cam);
    joints(pen, ed, cam);
    let wrong: Selection =
        desk.report.notes.iter().filter(|n| n.error).flat_map(|n| n.items.clone()).collect();
    spawns(pen, ed.map(), cam, 1.0);
    for &item in wrong.iter().filter(|i| model::exists(ed.map(), **i)) {
        let pulse = 0.55 + 0.35 * (time() * 4.0).sin();
        outline(pen, ed.map(), item, cam, rgb(RED).with_alpha(pulse), 5.0);
    }
    if let Some(item) = ed.hover.filter(|i| !ed.doc.sel.contains(i) && !ed.busy())
        && matches!(ed.tool, Tool::Select | Tool::Link(_))
        && model::exists(ed.map(), item)
    {
        for part in model::whole(ed.map(), item) {
            outline(pen, ed.map(), part, cam, rgb(PAPER).with_alpha(0.75), 3.0);
        }
    }
    if ed.mirror {
        let twins = model::with_twins(ed.map(), &ed.doc.sel);
        for &t in twins.iter().filter(|t| !ed.doc.sel.contains(t)) {
            outline(pen, ed.map(), t, cam, rgb(BLUE).with_alpha(0.8), 3.0);
        }
    }
    for &item in &ed.doc.sel {
        if model::exists(ed.map(), item) {
            outline(pen, ed.map(), item, cam, rgb(INK).with_alpha(0.7), 7.0);
        }
    }
    for &item in &ed.doc.sel {
        if model::exists(ed.map(), item) {
            outline(pen, ed.map(), item, cam, rgb(YELLOW), 3.5);
        }
    }
    let on_map = desk.dialog.is_none() && !desk.im.covers(desk.im.mouse);
    if on_map && let Some(part) = ed.ghost() {
        ghost(pen, &part, cam);
        if ed.mirror && !model::is_symmetric(&part) {
            pen.faded(0.5, |pen| ghost(pen, &model::mirrored(&part), cam));
        }
    }
    corners(pen, ed, cam);
    grips(pen, desk, cam);
    let ed = &desk.ed;
    if let Some((a, b)) = ed.marquee() {
        let (a, b) = (cam.to_screen(a), cam.to_screen(b));
        let r = Rect2::new(a, V2::ZERO).expand(b);
        pen.fill(r, rgb(YELLOW).with_alpha(0.12));
        pen.round_line(r, 4.0, 2.0, rgb(YELLOW));
    }
    if let Some((a, b)) = ed.rope() {
        let (a, b) = (cam.to_screen(a), cam.to_screen(b));
        pen.line(a, b, 6.0, rgb(INK));
        pen.line(a, b, 3.0, rgb(YELLOW));
    }
    if ed.busy() && ed.marquee().is_none() {
        measure(pen, ed, cam);
    }
}

/// Everything outside of what one sees in a game is dark, with the way it is still there.
fn surround(pen: &mut Pen, map: &MapDef, cam: Camera) {
    let (a, b) = (cam.to_screen(map.half_size * -1.0), cam.to_screen(map.half_size));
    let dark = rgb(NIGHTLY).with_alpha(0.72);
    pen.fill(rect(0.0, 0.0, W, a.y.max(0.0)), dark);
    pen.fill(rect(0.0, b.y, W, (H - b.y).max(0.0)), dark);
    let (top, bottom) = (a.y.max(0.0), b.y.min(H));
    if bottom > top {
        pen.fill(rect(0.0, top, a.x.max(0.0), bottom - top), dark);
        pen.fill(rect(b.x, top, (W - b.x).max(0.0), bottom - top), dark);
    }
    let frame = Rect2::new(a, b - a);
    pen.round_line(frame.grow(4.0), 6.0, 4.0, rgb(PANEL_HI));
    // Who gets past the red line is out, and who is past the yellow one has to hurry. The top is
    // too far away to matter. See `MapDef::is_out`.
    let (side, low) = (map.half_size.x + map.kill_margin, map.half_size.y + map.kill_margin);
    let (end, high) = (side + MapDef::SIDE_REACH, -map.half_size.y * 3.0);
    let mut line = |a: (f32, f32), b: (f32, f32), color: u32| {
        let (a, b) = (cam.to_screen(vec2(a.0, a.1)), cam.to_screen(vec2(b.0, b.1)));
        dashes(pen, a, b, 14.0, 2.0, rgb(color).with_alpha(0.45));
    };
    for s in [-1.0, 1.0] {
        line((side * s, high), (side * s, low), YELLOW);
        line((end * s, high), (end * s, low), RED);
        line((0.0, low), (end * s, low), RED);
    }
}

fn dashes(pen: &mut Pen, a: V2, b: V2, dash: f32, width: f32, color: Color) {
    let n = ((b - a).length() / dash / 2.0).ceil().clamp(1.0, 200.0) as i32;
    for i in 0..n {
        let k = |j: f32| a + (b - a) * (j / n as f32);
        pen.line(k(i as f32), k(i as f32 + 0.5), width, color);
    }
}

fn grid(pen: &mut Pen, ed: &Editor, cam: Camera) {
    // Not more lines than one can tell apart.
    let mut step = ed.step;
    while step * cam.zoom < 11.0 {
        step *= 2.0;
    }
    let half = ed.map().half_size;
    let (a, b) = (cam.to_screen(half * -1.0), cam.to_screen(half));
    let shade = |i: i32| {
        let whole = (i as f32 * step).rem_euclid(1.0) < 1e-3;
        Color::WHITE.with_alpha(if i == 0 {
            0.26
        } else if whole {
            0.13
        } else {
            0.06
        })
    };
    let n = (half.x / step) as i32;
    for i in -n..=n {
        let x = cam.to_screen(vec2(i as f32 * step, 0.0)).x;
        pen.fill(rect(x - 0.75, a.y, 1.5, b.y - a.y), shade(i));
    }
    let n = (half.y / step) as i32;
    for i in -n..=n {
        let y = cam.to_screen(vec2(0.0, i as f32 * step)).y;
        pen.fill(rect(a.x, y - 0.75, b.x - a.x, 1.5), shade(i));
    }
}

fn mirror_line(pen: &mut Pen, map: &MapDef, cam: Camera) {
    let (a, b) =
        (cam.to_screen(vec2(0.0, -map.half_size.y)), cam.to_screen(vec2(0.0, map.half_size.y)));
    dashes(pen, a, b, 12.0, 4.0, rgb(BLUE));
    let c = a + v2(0.0, -2.0);
    pen.circle(c, 17.0, rgb(BLUE));
    sign(pen, "mirror", c, 10.0, rgb(PAPER), rgb(BLUE));
}

/// Outline in pixels.
fn shape(map: &MapDef, item: Item, cam: Camera) -> Vec<V2> {
    model::outline(map, item).into_iter().map(|p| cam.to_screen(p)).collect()
}

fn outline(pen: &mut Pen, map: &MapDef, item: Item, cam: Camera, color: Color, width: f32) {
    let mut points = shape(map, item, cam);
    if points.len() > 2 {
        points.push(points[0]);
    }
    if points.len() == 2 && points[0].distance_to(points[1]) < 4.0 {
        pen.ring(points[0], 15.0, width, color);
        return;
    }
    pen.path(&points, width, color);
}

fn spawns(pen: &mut Pen, map: &MapDef, cam: Camera, alpha: f32) {
    for (i, &p) in map.spawns.iter().enumerate() {
        let c = cam.to_screen(p);
        spawn(pen, c, model::BLOB * cam.zoom, i, 0.75 * alpha);
    }
}
fn spawn(pen: &mut Pen, c: V2, r: f32, i: usize, alpha: f32) {
    pen.faded(alpha, |pen| {
        for k in 0..8 {
            let a = k as f32 / 8.0 * TAU + time() * 0.5;
            pen.arc(c, r + 5.0, a, a + 0.45, 3.0, rgb(PAPER));
        }
        let look = PlayerLook { color: i as u8, ..Default::default() };
        blob(pen, c, r * 0.9, look, Pose::default());
    });
}

/// Where things travel to.
fn paths(pen: &mut Pen, ed: &Editor, cam: Camera) {
    let map = ed.map();
    let statics = map.statics.iter().enumerate().map(|(i, s)| (Item::Static(i), s.motion));
    let hazards = map.hazards.iter().enumerate().map(|(i, h)| (Item::Hazard(i), h.motion));
    let moving = statics.chain(hazards).filter_map(|(item, motion)| {
        let m = motion.filter(|m| m.period > 0.0)?;
        Some((item, m.offset, ed.doc.sel.contains(&item), rgb(PAPER)))
    });
    let doors = map.plates.iter().enumerate().flat_map(|(i, p)| {
        p.doors.iter().filter(|d| (d.piece as usize) < map.statics.len()).map(move |d| {
            let item = Item::Static(d.piece as usize);
            let chosen = [item, Item::Plate(i)].iter().any(|i| ed.doc.sel.contains(i));
            (item, d.offset, chosen, plate_color(i))
        })
    });
    for (item, offset, chosen, plain) in moving.chain(doors) {
        let by = cam.to_screen(offset) - cam.to_screen(Vec2::ZERO);
        let mut points: Vec<V2> = shape(map, item, cam).into_iter().map(|p| p + by).collect();
        points.push(points[0]);
        let color = if chosen { rgb(YELLOW) } else { plain };
        for pair in points.windows(2) {
            dashes(
                pen,
                pair[0],
                pair[1],
                9.0,
                2.5,
                color.with_alpha(if chosen { 0.9 } else { 0.4 }),
            );
        }
        if chosen {
            let from = cam.to_screen(model::pose(map, item).0);
            arrow(pen, from, from + by, rgb(YELLOW));
        }
    }
}

/// What buttons are connected with, and how far magnets reach.
fn wires(pen: &mut Pen, ed: &Editor, cam: Camera) {
    let map = ed.map();
    for (i, p) in map.plates.iter().enumerate() {
        let from = cam.to_screen(p.pos);
        for s in p.doors.iter().filter_map(|d| map.statics.get(d.piece as usize)) {
            let to = cam.to_screen(s.pos);
            dashes(pen, from, to, 8.0, 6.0, rgb(INK).with_alpha(0.5));
            dashes(pen, from, to, 8.0, 3.0, plate_color(i));
            pen.circle(to, 6.0, rgb(INK));
            pen.circle(to, 4.0, plate_color(i));
        }
    }
    for (i, m) in map.magnets.iter().enumerate() {
        let chosen = ed.doc.sel.contains(&Item::Magnet(i));
        let color = if chosen { rgb(YELLOW) } else { rgb(PAPER).with_alpha(0.4) };
        let (c, r) = (cam.to_screen(m.pos), m.radius * cam.zoom);
        for k in 0..24 {
            let a = k as f32 / 24.0 * TAU;
            pen.arc(c, r, a, a + 0.14, 2.5, color);
        }
    }
}

fn arrow(pen: &mut Pen, a: V2, b: V2, color: Color) {
    let along = (b - a).normalized_or_zero();
    let side = v2(-along.y, along.x);
    if a.distance_to(b) < 14.0 {
        return;
    }
    let neck = b - along * 14.0;
    let head = [b + along * 4.0, neck + side * 11.0, neck - side * 11.0];
    pen.line(a, neck, 9.0, rgb(INK));
    pen.path(&[head[0], head[1], head[2], head[0]], 6.0, rgb(INK));
    pen.line(a, neck, 4.0, color);
    pen.poly(&head, color);
}

fn joints(pen: &mut Pen, ed: &Editor, cam: Camera) {
    let map = ed.map();
    for (i, j) in map.joints.iter().enumerate() {
        let (a, b) = model::anchors(map, i);
        let (a, b) = (cam.to_screen(a), cam.to_screen(b));
        let r = (0.2 * cam.zoom).clamp(6.0, 12.0);
        let color = if ed.doc.sel.contains(&Item::Joint(i)) { rgb(YELLOW) } else { rgb(PAPER) };
        match j.kind {
            JointKind::Hinge { motor, .. } => {
                pen.circle(a, r + 2.0, rgb(INK));
                sign(pen, "pin", a, r, color, rgb(INK));
                if let Some(m) = motor {
                    let dir = m.speed.signum();
                    let (from, to) = if dir > 0.0 { (-2.4, -0.4) } else { (-2.74, -0.74) };
                    pen.arc(a, r + 9.0, from, to, 3.0, color);
                    let end = if dir > 0.0 { to } else { from };
                    let tip = a + V2::from_angle(end) * (r + 9.0);
                    pen.circle(tip, 5.0, color);
                }
            }
            JointKind::Rope { .. } => {
                for p in [a, b] {
                    pen.circle(p, r * 0.75 + 2.0, rgb(INK));
                    pen.circle(p, r * 0.75, color);
                }
            }
            JointKind::Weld => {
                pen.circle(a, r + 2.0, rgb(INK));
                sign(pen, "glue", a, r, color, rgb(INK));
            }
        }
    }
}

/// What would be placed.
fn ghost(pen: &mut Pen, part: &MapDef, cam: Camera) {
    for item in model::all(part) {
        let points = shape(part, item, cam);
        match item {
            Item::Spawn(i) => {
                spawn(pen, cam.to_screen(part.spawns[i]), model::BLOB * cam.zoom, i, 0.8)
            }
            Item::Joint(_) => {
                pen.line(points[0], points[1], 3.0, rgb(YELLOW).with_alpha(0.8));
            }
            _ => {
                pen.poly(&points, rgb(YELLOW).with_alpha(0.28));
                outline(pen, part, item, cam, rgb(YELLOW).with_alpha(0.9), 3.0);
            }
        }
    }
}

fn corners(pen: &mut Pen, ed: &Editor, cam: Camera) {
    if ed.tool != Tool::Make(super::palette::Make::Polygon) {
        return;
    }
    let next = cam.to_screen(ed.snapped(ed.pointer));
    let mut points: Vec<V2> = ed.corners.iter().map(|p| cam.to_screen(*p)).collect();
    points.push(next);
    if ed.corners.len() > 1 {
        let hull: Vec<Vec2> = ed.corners.iter().copied().chain([ed.snapped(ed.pointer)]).collect();
        let hull: Vec<V2> = model::hull(&hull).into_iter().map(|p| cam.to_screen(p)).collect();
        if hull.len() > 2 {
            pen.poly(&hull, rgb(YELLOW).with_alpha(0.25));
        }
    }
    if points.len() > 1 {
        pen.path(&points, 3.0, rgb(YELLOW));
    }
    for p in &points {
        pen.circle(*p, 8.0, rgb(INK));
        pen.circle(*p, 5.5, rgb(PAPER));
    }
}

fn grips(pen: &mut Pen, desk: &Desk, cam: Camera) {
    let ed = &desk.ed;
    let near = if ed.busy() { None } else { ed.grip_at(ed.pointer, desk.reach()) };
    let on_map = !desk.im.covers(desk.im.mouse);
    for g in ed.grips(desk.reach()) {
        let c = cam.to_screen(g.at);
        let hot = on_map && near == Some(g);
        let r = if hot { 10.0 } else { 7.5 };
        let fill = if hot { rgb(YELLOW) } else { rgb(PAPER) };
        match g.handle {
            Handle::Size(..) => {
                pen.circle(c, r + 3.0, rgb(INK));
                pen.circle(c, r, fill);
            }
            Handle::Corner(_) => pen.at(c, PI / 4.0, V2::ONE, |pen| {
                pen.fill(rect(-r - 2.0, -r - 2.0, 2.0 * r + 4.0, 2.0 * r + 4.0), rgb(INK));
                pen.fill(rect(-r + 1.0, -r + 1.0, 2.0 * r - 2.0, 2.0 * r - 2.0), fill);
            }),
            Handle::Edge(_) => {
                pen.circle(c, r, rgb(INK));
                sign(pen, "plus", c, r * 0.6, fill, rgb(INK));
            }
            Handle::Turn => {
                pen.circle(c, r + 7.0, rgb(INK));
                sign(pen, "turn", c, r + 3.5, fill, rgb(INK));
            }
            Handle::Travel | Handle::Door(_) => {
                pen.circle(c, r + 4.0, rgb(INK));
                pen.ring(c, r, 4.0, rgb(YELLOW));
                pen.circle(c, r * 0.45, fill);
            }
            Handle::Aim => {
                if let Some(&item) = ed.doc.sel.first() {
                    arrow(pen, cam.to_screen(model::pose(ed.map(), item).0), c, rgb(GREEN));
                }
                if hot {
                    pen.ring(c, 14.0, 3.0, rgb(YELLOW));
                }
            }
            Handle::Anchor(_) => {
                pen.circle(c, r + 4.0, rgb(INK));
                pen.circle(c, r + 0.5, rgb(YELLOW));
                pen.circle(c, r * 0.4, rgb(INK));
            }
        }
    }
    if let (Tool::Link(link), true) = (ed.tool, on_map && !ed.busy()) {
        let c = cam.to_screen(ed.pointer) + v2(20.0, 20.0);
        pen.circle(c, 16.0, rgb(INK));
        sign(pen, link.sign(), c, 11.0, rgb(YELLOW), rgb(INK));
    }
}

/// Numbers next to what is being dragged.
fn measure(pen: &mut Pen, ed: &Editor, cam: Camera) {
    use super::im::plain;
    let map = ed.map();
    let sel = &ed.doc.sel;
    let Some((lo, hi)) = model::bounds_of(map, sel) else { return };
    let mut text = format!("{} × {}", plain(hi.x - lo.x), plain(hi.y - lo.y));
    if let [item] = sel.iter().copied().collect::<Vec<_>>()[..] {
        let (_, rot) = model::pose(map, item);
        let half = model::half_size(map, item);
        text = match item {
            Item::Spawn(_) | Item::Joint(_) => String::new(),
            Item::Cannon(i) => format!("{} m/s", plain(map.cannons[i].power)),
            Item::Beam(_) => format!("{} m", plain(half.x * 2.0)),
            Item::Magnet(i) => format!("reach {} m", plain(map.magnets[i].radius)),
            Item::Pad(i) => format!("{} m/s", plain(map.bounce_pads[i].launch.length())),
            _ => format!("{} × {}", plain(half.x * 2.0), plain(half.y * 2.0)),
        };
        if rot.abs() > 1e-3 {
            text += &format!("   {}°", rot.to_degrees().round());
        }
    }
    let at = cam.to_screen(vec2((lo.x + hi.x) / 2.0, hi.y)) + v2(0.0, 34.0);
    let place = format!("{}, {}", plain((lo.x + hi.x) / 2.0), plain(-(lo.y + hi.y) / 2.0));
    let line = if text.is_empty() { place } else { format!("{text}   at {place}") };
    let style = display(19.0, rgb(PAPER));
    let w = pen.width(&line, style) + 28.0;
    pen.glass(rect(at.x - w / 2.0, at.y - 16.0, w, 32.0), 12.0);
    pen.text(&line, at, style);
}
