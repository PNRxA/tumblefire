use super::check::check;
use super::fields::{self, Id, Value};
use super::hand::{Hand, Spot};
use super::im::Im;
use super::model::{self, Item, Selection};
use super::palette::{self, GROUPS, Make};
use super::tools::{Editor, Handle, Link, Mods, Tool};
use crate::ui::kit::v2;
use tumblefire_core::Vec2;
use tumblefire_core::maps::{self, decode_share, encode_share, problems, validate, validate_fully};
use tumblefire_core::math::vec2;
use tumblefire_core::protocol::*;

const REACH: f32 = 0.2;
const PLAIN: Mods = Mods { shift: false, ctrl: false, alt: false };
const ALT: Mods = Mods { alt: true, ..PLAIN };
const SHIFT: Mods = Mods { shift: true, ..PLAIN };
const CTRL: Mods = Mods { ctrl: true, ..PLAIN };

fn drag(e: &mut Editor, from: Vec2, to: Vec2, mods: Mods) {
    e.press(from, REACH, mods, false);
    for i in 1..=4 {
        e.drag(from.lerp(to, i as f32 / 4.0), REACH, mods);
    }
    e.release(to, REACH, mods);
}
fn click(e: &mut Editor, at: Vec2, mods: Mods) {
    e.press(at, REACH, mods, false);
    e.release(at, REACH, mods);
}
fn make(e: &mut Editor, make: Make, from: Vec2, to: Vec2) {
    e.take_tool(Tool::Make(make));
    drag(e, from, to, PLAIN);
}
/// Only a floor and spawn points.
fn blank() -> MapDef {
    let mut map = palette::blank();
    map.statics.truncate(1);
    map
}
fn near(a: Vec2, b: Vec2) -> bool {
    a.distance(b) < 0.02
}
fn everything() -> impl Iterator<Item = Make> {
    GROUPS.iter().flat_map(|g| g.1.iter().copied()).chain([Make::Spawn])
}
/// Whether every element has a mirror image.
fn symmetric(map: &MapDef) -> bool {
    model::is_symmetric(map)
}

#[test]
fn blank_map_is_playable() {
    let map = palette::blank();
    assert_eq!(validate_fully(&map), Ok(()));
    assert!(check(&map).notes.is_empty(), "{:?}", check(&map).notes);
    assert!(symmetric(&map));
}

#[test]
fn everything_can_be_placed_where_there_is_room() {
    for m in everything().filter(|m| *m != Make::Polygon) {
        for (to, mirror) in [(vec2(5.0, 1.0), false), (vec2(5.0, 1.0), true)] {
            let mut e = Editor::new(blank());
            e.mirror = mirror;
            let before = model::all(e.map()).len();
            e.take_tool(Tool::Make(m));
            e.drag(to, REACH, PLAIN);
            let ghost = e.ghost().expect("a preview");
            click(&mut e, to, PLAIN);
            assert!(model::all(e.map()).len() > before, "{m:?}");
            assert!(!e.doc.sel.is_empty(), "{m:?} is not selected");
            assert_eq!(e.tool, Tool::Select);
            // What was shown is what one gets.
            assert_eq!(model::extract(e.map(), &e.doc.sel), {
                let mut g = ghost;
                g.name = String::new();
                g
            });
            assert_eq!(validate(e.map()), Ok(()), "{m:?}, mirror {mirror}");
            if mirror && m != Make::Windmill && m != Make::Portals {
                assert!(symmetric(e.map()), "{m:?}");
            }
            assert!(e.undo());
            assert_eq!(*e.map(), blank());
            assert!(!e.undo());
        }
        // Drawn out.
        let mut e = Editor::new(blank());
        make(&mut e, m, vec2(-6.0, 1.0), vec2(-2.0, 0.0));
        assert_eq!(validate(e.map()), Ok(()), "{m:?} drawn");
    }
}

#[test]
fn things_are_drawn_to_size() {
    let mut e = Editor::new(blank());
    make(&mut e, Make::Block, vec2(-6.1, 1.1), vec2(-2.1, -0.4));
    let s = &e.map().statics[1];
    assert_eq!((s.pos, &s.shape), (vec2(-4.0, 0.25), &Shape::rect(4.0, 1.5)));
    // A drag in between counts as one step.
    assert_eq!(e.doc.undo_depth(), 1);
    // Tiny ones stay large enough.
    make(&mut e, Make::Block, vec2(3.0, 0.0), vec2(3.4, 0.0));
    assert_eq!(validate(e.map()), Ok(()));
}

#[test]
fn crates_stand_on_the_floor() {
    let mut e = Editor::new(blank());
    e.take_tool(Tool::Make(Make::Crate));
    click(&mut e, vec2(0.1, 4.7), PLAIN);
    assert!((e.map().props[0].pos.y - 4.99).abs() < 0.01, "{:?}", e.map().props[0]);
    // Also after having been moved.
    drag(&mut e, vec2(0.0, 5.0), vec2(6.1, 5.3), PLAIN);
    let p = e.map().props[0].pos;
    assert!(near(p, vec2(6.0, 4.99)), "{p:?}");
}

#[test]
fn selecting() {
    let mut e = Editor::new(blank());
    make(&mut e, Make::Block, vec2(-6.0, 0.0), vec2(-4.0, -1.0));
    make(&mut e, Make::Block, vec2(4.0, 0.0), vec2(6.0, -1.0));
    let (a, b) = (Item::Static(1), Item::Static(2));
    click(&mut e, vec2(-5.0, -0.5), PLAIN);
    assert_eq!(e.doc.sel, [a].into());
    click(&mut e, vec2(5.0, -0.5), SHIFT);
    assert_eq!(e.doc.sel, [a, b].into());
    click(&mut e, vec2(5.0, -0.5), SHIFT);
    assert_eq!(e.doc.sel, [a].into());
    click(&mut e, vec2(0.0, -4.0), PLAIN);
    assert!(e.doc.sel.is_empty());
    drag(&mut e, vec2(-7.0, -3.0), vec2(7.0, 1.0), PLAIN);
    assert_eq!(e.doc.sel, [a, b].into());
    assert_eq!(e.doc.undo_depth(), 2, "selecting is not a step");
    // Both move together.
    drag(&mut e, vec2(5.0, -0.5), vec2(5.0, -2.5), PLAIN);
    assert_eq!(e.map().statics[1].pos, vec2(-5.0, -2.5));
    assert_eq!(e.map().statics[2].pos, vec2(5.0, -2.5));
    e.delete();
    assert_eq!(*e.map(), blank());
    e.undo();
    assert_eq!(e.doc.sel, [a, b].into(), "selected again");
    e.select_all();
    assert_eq!(e.doc.sel.len(), 11);
}

#[test]
fn copies() {
    let mut e = Editor::new(blank());
    make(&mut e, Make::Seesaw, vec2(-6.0, 0.0), vec2(-2.0, 0.0));
    let sel = e.doc.sel.clone();
    assert!(e.copy());
    e.paste(vec2(5.0, 0.0));
    let map = e.map();
    assert_eq!((map.props.len(), map.joints.len()), (2, 2));
    assert_eq!(map.joints[1].b, BodyRef::Prop(1));
    let (a, b) = model::anchors(map, 1);
    assert!(near(a, b), "{a:?} {b:?}");
    e.duplicate();
    assert_eq!(e.map().joints[2].b, BodyRef::Prop(2));
    e.doc.select(sel);
    e.cut_out();
    // The others are still attached to themselves.
    assert_eq!(
        e.map().joints.iter().map(|j| j.b).collect::<Vec<_>>(),
        [BodyRef::Prop(0), BodyRef::Prop(1)]
    );
    assert_eq!(validate(e.map()), Ok(()));
    // Ctrl-drag leaves the original.
    let n = e.map().props.len();
    let at = e.map().props[0].pos + vec2(1.0, 0.0);
    drag(&mut e, at, at + vec2(0.0, -3.0), CTRL);
    assert_eq!(e.map().props.len(), n + 1);
    e.undo();
    assert_eq!(e.map().props.len(), n);
}

#[test]
fn joints_follow() {
    let mut e = Editor::new(blank());
    e.take_tool(Tool::Make(Make::Swing));
    click(&mut e, vec2(-4.0, 0.0), PLAIN);
    let rope = |e: &Editor, i: usize| {
        let (a, b) = model::anchors(e.map(), i);
        let JointKind::Rope { length } = e.map().joints[i].kind else { panic!() };
        (a, b, length)
    };
    drag(&mut e, vec2(-4.0, 0.0), vec2(2.0, 1.0), PLAIN);
    for i in 0..2 {
        let (a, b, length) = rope(&e, i);
        assert!((a.x - b.x).abs() < 0.01 && a.y == -9.0, "{a:?} {b:?}");
        assert!((length - a.distance(b)).abs() < 0.01);
    }
    // The upper end alone.
    e.doc.select([Item::Joint(0)].into());
    let (a, ..) = rope(&e, 0);
    drag(&mut e, a, a + vec2(-1.0, 0.0), PLAIN);
    let (a2, b, length) = rope(&e, 0);
    assert!(a2.x < a.x - 0.5 && (length - a2.distance(b)).abs() < 0.01);
    assert_eq!(validate(e.map()), Ok(()));
    // Resizing keeps the ropes near the ends.
    e.doc.select([Item::Prop(0)].into());
    fields_set(&mut e, Id::Width, 6.0);
    let b = &e.map().joints[1].anchor_b;
    assert!((b.x - 1.6 * 6.0 / 3.6).abs() < 0.01, "{b:?}");

    // A windmill is taken as a whole, and part of it with Alt.
    let mut e = Editor::new(blank());
    e.take_tool(Tool::Make(Make::Windmill));
    click(&mut e, vec2(0.0, -2.0), PLAIN);
    click(&mut e, vec2(0.0, -6.0), PLAIN);
    click(&mut e, vec2(0.0, -2.0), PLAIN);
    assert_eq!(e.doc.sel.len(), 2);
    drag(&mut e, vec2(0.0, -2.0), vec2(0.0, -3.0), PLAIN);
    let (a, b) = model::anchors(e.map(), 0);
    assert!(near(a, b) && near(a, e.map().props[1].pos), "{a:?} {b:?}");
    click(&mut e, vec2(0.0, -6.0), PLAIN);
    let on = e.map().props[0].pos + Vec2::from_angle(0.3) * 2.0;
    click(&mut e, on, ALT);
    assert_eq!(e.doc.sel, [Item::Prop(0)].into());
    e.delete();
    assert!(e.map().joints.is_empty());
}

fn fields_set(e: &mut Editor, id: Id, v: f32) {
    e.set(id, Value::Number(v));
}

#[test]
fn links() {
    let mut e = Editor::new(blank());
    make(&mut e, Make::Plank, vec2(-3.0, 0.0), vec2(1.0, 0.0));
    let centre = e.map().props[0].pos;
    e.take_tool(Tool::Link(Link::Pin));
    click(&mut e, vec2(8.0, -3.0), PLAIN);
    assert!(e.say.take().is_some() && e.map().joints.is_empty());
    click(&mut e, centre + vec2(0.1, 0.0), PLAIN);
    assert_eq!(e.map().joints[0].anchor_a, centre);
    e.take_tool(Tool::Make(Make::Crate));
    click(&mut e, vec2(5.0, -2.0), PLAIN);
    let crate_at = e.map().props[1].pos;
    e.take_tool(Tool::Link(Link::Rope));
    drag(&mut e, crate_at, centre + vec2(1.5, 0.0), PLAIN);
    assert_eq!(e.map().joints[1].a, BodyRef::Prop(1));
    e.take_tool(Tool::Link(Link::Rope));
    drag(&mut e, crate_at, vec2(5.0, -7.0), PLAIN);
    assert_eq!(
        (e.map().joints[2].a, e.map().joints[2].anchor_a),
        (BodyRef::World, vec2(5.0, -7.0))
    );
    assert_eq!(validate(e.map()), Ok(()));
    e.take_tool(Tool::Link(Link::Glue));
    click(&mut e, crate_at, PLAIN);
    assert!(e.say.is_some());
}

#[test]
fn handles() {
    let mut e = Editor::new(blank());
    make(&mut e, Make::Block, vec2(-6.0, 0.0), vec2(-2.0, -1.0));
    let pull = |e: &mut Editor, handle: Handle, to: Vec2, mods: Mods| {
        let grip = e.grips(REACH).into_iter().find(|g| g.handle == handle);
        let from = grip.unwrap_or_else(|| panic!("no {handle:?}")).at;
        drag(e, from, to, mods);
    };
    // One side only; the other stays.
    pull(&mut e, Handle::Size(1, 0), vec2(0.1, 3.0), PLAIN);
    let s = |e: &Editor| e.map().statics[1].clone();
    assert_eq!((s(&e).pos, s(&e).shape), (vec2(-3.0, -0.5), Shape::rect(6.0, 1.0)));
    pull(&mut e, Handle::Size(-1, -1), vec2(-7.0, -2.0), PLAIN);
    assert_eq!((s(&e).pos, s(&e).shape), (vec2(-3.5, -1.0), Shape::rect(7.0, 2.0)));
    // Past the other side: as small as it gets.
    pull(&mut e, Handle::Size(1, 0), vec2(-12.0, -1.0), PLAIN);
    assert!((model::half_size(e.map(), Item::Static(1)).x - 0.1).abs() < 1e-3);
    assert!((s(&e).pos.x + 6.9).abs() < 0.01);
    e.undo();
    // With Shift both sides.
    pull(&mut e, Handle::Size(1, 0), vec2(1.0, 0.0), SHIFT);
    assert_eq!((s(&e).pos, s(&e).shape), (vec2(-3.5, -1.0), Shape::rect(9.0, 2.0)));
    // Turned to the right by about 80 degrees, that is 75.
    let mid = s(&e).pos;
    pull(&mut e, Handle::Turn, mid + Vec2::from_angle(-0.17) * 3.0, PLAIN);
    assert!((s(&e).rot.to_degrees() - 75.0).abs() < 0.1, "{}", s(&e).rot.to_degrees());
    // Still resized along its own axes.
    let edge = e.grips(REACH).into_iter().find(|g| g.handle == Handle::Size(1, 0)).unwrap().at;
    let to = edge + Vec2::from_angle(s(&e).rot);
    pull(&mut e, Handle::Size(1, 0), to, PLAIN);
    assert!((model::half_size(e.map(), Item::Static(1)).x - 5.0).abs() < 0.01);

    // Corners.
    e.set(Id::Angle, Value::Number(0.0));
    assert!(e.can_cut());
    e.cut();
    pull(&mut e, Handle::Edge(0), vec2(-3.0, -4.0), PLAIN);
    assert_eq!(model::outline(e.map(), Item::Static(1)).len(), 5);
    assert!(model::outline(e.map(), Item::Static(1)).iter().any(|p| near(*p, vec2(-3.0, -4.0))));
    let before = e.map().clone();
    pull(&mut e, Handle::Corner(1), vec2(-3.0, 9.0), PLAIN);
    assert!(model::is_convex(&model::outline(e.map(), Item::Static(1))));
    e.doc.undo();
    let top = vec2(-3.0, -4.0);
    e.doc.select([Item::Static(1)].into());
    if *e.map() != before {
        e.doc.redo();
    }
    if e.map().statics[1] == before.statics[1] {
        e.press(top, REACH, PLAIN, true);
        e.release(top, REACH, PLAIN);
        assert_eq!(model::outline(e.map(), Item::Static(1)).len(), 4);
    }

    // Arrows and paths.
    make(&mut e, Make::Pad, vec2(8.0, 5.3), vec2(8.0, 5.3));
    let at = e.map().bounce_pads[0].pos;
    pull(&mut e, Handle::Aim, at + vec2(2.0, -2.0), PLAIN);
    let l = e.map().bounce_pads[0].launch;
    assert!((l.angle().to_degrees() + 45.0).abs() < 0.1 && l.length() > 10.0, "{l:?}");
    make(&mut e, Make::Mover, vec2(4.0, -3.0), vec2(7.0, -3.0));
    let i = e.map().statics.len() - 1;
    let at = e.map().statics[i].pos;
    pull(&mut e, Handle::Travel, at + vec2(0.1, -4.1), PLAIN);
    assert_eq!(e.map().statics[i].motion.unwrap().offset, vec2(0.0, -4.0));
    assert_eq!(validate(e.map()), Ok(()));
}

#[test]
fn shapes_from_corners() {
    let mut e = Editor::new(blank());
    e.take_tool(Tool::Make(Make::Polygon));
    for (x, y) in [(-6.0, 0.0), (-4.0, -2.0), (-2.0, 0.0), (-4.0, -0.5)] {
        click(&mut e, vec2(x, y), PLAIN);
    }
    assert_eq!(e.corners.len(), 4);
    // Back at the first one; the dent is dropped.
    click(&mut e, vec2(-6.0, 0.05), PLAIN);
    let Shape::Poly { points } = &e.map().statics[1].shape else { panic!() };
    assert_eq!(points.len(), 3);
    assert_eq!(validate(e.map()), Ok(()));
    e.take_tool(Tool::Make(Make::Polygon));
    click(&mut e, vec2(3.0, 0.0), PLAIN);
    assert!(e.escape() && e.corners.is_empty());
    assert!(e.escape() && e.tool == Tool::Select);
}

#[test]
fn both_sides_at_once() {
    let mut e = Editor::new(blank());
    e.mirror = true;
    make(&mut e, Make::Slope, vec2(-8.0, 4.0), vec2(-5.0, 2.0));
    assert_eq!(e.map().statics.len(), 3);
    assert!(symmetric(e.map()));
    drag(&mut e, vec2(-6.0, 3.5), vec2(-7.0, 1.5), PLAIN);
    assert!(symmetric(e.map()));
    assert!(near(e.map().statics[1].pos, vec2(-7.5, 1.0)), "{:?}", e.map().statics[1].pos);
    e.set(Id::Surface, Value::Choice(1));
    assert_eq!(e.map().statics[2].surface, Surface::Ice);
    e.turn_by(0.5);
    assert!(symmetric(e.map()));
    // Both selected: they still go in opposite directions.
    e.doc.select([Item::Static(1), Item::Static(2)].into());
    e.nudge(vec2(0.5, 0.0));
    assert!(symmetric(e.map()));
    // The floor stays in the middle and grows to both sides.
    e.doc.select([Item::Static(0)].into());
    drag(&mut e, vec2(12.0, 7.0), vec2(14.0, 7.0), PLAIN);
    assert_eq!(e.map().statics[0].pos.x, 0.0);
    assert_eq!(e.map().statics[0].shape, Shape::rect(28.0, 3.0));
    // Contraptions with their joints.
    e.take_tool(Tool::Make(Make::Swing));
    click(&mut e, vec2(-6.0, -4.0), PLAIN);
    assert_eq!((e.map().props.len(), e.map().joints.len()), (2, 4));
    let at = e.map().props[0].pos;
    drag(&mut e, at, at + vec2(1.5, -1.0), PLAIN);
    assert!(symmetric(e.map()));
    assert!(near(e.map().props[1].pos, vec2(-e.map().props[0].pos.x, e.map().props[0].pos.y)));
    for i in 0..4 {
        let (a, b) = model::anchors(e.map(), i);
        assert!((a.x - b.x).abs() < 0.02, "{a:?} {b:?}");
    }
    assert_eq!(validate(e.map()), Ok(()));
    // Deleting one deletes both.
    e.delete();
    assert!(e.map().props.is_empty() && e.map().joints.is_empty());
    let spawns = e.map().spawns.len();
    click(&mut e, vec2(1.5, 4.88), PLAIN);
    e.delete();
    assert_eq!(e.map().spawns.len(), spawns - 2);
    // Links between mirrored things.
    make(&mut e, Make::Plank, vec2(-6.0, -4.0), vec2(-3.0, -4.0));
    e.take_tool(Tool::Link(Link::Pin));
    let at = e.map().props[0].pos;
    click(&mut e, at, PLAIN);
    assert_eq!(e.map().joints.len(), 2);
    assert!(symmetric(e.map()));
}

#[test]
fn symmetry_on_demand() {
    let mut e = Editor::new(blank());
    make(&mut e, Make::Ledge, vec2(-8.0, 1.0), vec2(-5.0, 1.0));
    make(&mut e, Make::Bridge, vec2(-9.0, -3.0), vec2(-3.0, -3.0));
    make(&mut e, Make::Lava, vec2(5.0, 1.0), vec2(9.0, 0.0));
    assert!(!symmetric(e.map()));
    let before = e.map().clone();
    e.symmetric(true);
    assert!(symmetric(e.map()));
    assert_eq!((e.map().statics.len(), e.map().hazards.len()), (3, 0));
    assert_eq!(e.map().props.len(), before.props.len() * 2);
    assert_eq!(validate(e.map()), Ok(()));
    e.undo();
    assert_eq!(*e.map(), before);
    e.symmetric(false);
    assert_eq!((e.map().statics.len(), e.map().hazards.len()), (1, 2));
    assert!(e.map().props.is_empty());
    e.undo();
    e.doc.select([Item::Static(1)].into());
    e.copy_across();
    assert_eq!(e.map().statics.len(), 3);
    e.copy_across();
    assert_eq!(e.map().statics.len(), 3);
    assert!(e.say.is_some());
    // Flipping twice is not flipping.
    let before = e.map().clone();
    let sel: Selection = (0..e.map().props.len()).map(Item::Prop).collect();
    e.doc.select(sel);
    e.flip();
    assert_ne!(*e.map(), before);
    assert_eq!(validate(e.map()), Ok(()));
}

#[test]
fn built_in_maps_are_symmetric_to_the_editor() {
    for map in maps::all() {
        let flipped = model::mirrored(&map);
        assert_eq!(validate(&flipped), Ok(()), "{}", map.name);
        let back = model::mirrored(&flipped);
        for item in model::all(&map) {
            assert!(model::twin(&map, &back, item).is_some(), "{} {item:?}", map.name);
        }
        let without =
            model::all(&map).into_iter().filter(|i| model::twin(&map, &flipped, *i).is_none());
        let odd = without.count();
        assert!(odd * 3 < model::all(&map).len(), "{}: {odd} without image", map.name);
        // Same once more.
        let once = model::make_symmetric(&map, true);
        assert_eq!(validate(&once), Ok(()), "{}", map.name);
    }
}

#[test]
fn moving_everything_and_back_changes_nothing() {
    for map in maps::all() {
        let all: Selection = model::all(&map).into_iter().collect();
        let there =
            model::edit(&map, &all, false, 0.0, |m, s| model::translate(m, s, vec2(1.0, -0.5)));
        for i in 0..map.joints.len() {
            let ((a, b), (c, d)) = (model::anchors(&map, i), model::anchors(&there, i));
            assert!(near(c - a, vec2(1.0, -0.5)) && near(d - b, vec2(1.0, -0.5)));
        }
        // Prop by prop, joints have to keep up.
        let mut m = map.clone();
        for i in 0..map.props.len() {
            let whole = model::whole(&m, Item::Prop(i));
            m = model::edit(&m, &whole, false, 0.0, |m, s| model::translate(m, s, vec2(0.3, 0.2)));
        }
        let bad = problems(&m);
        assert!(
            !bad.iter().any(|e| matches!(e.part, maps::MapPart::Joint(_))),
            "{}: {bad:?}",
            map.name
        );
    }
}

#[test]
fn numbers_next_to_things() {
    let mut e = Editor::new(maps::all().remove(8));
    for item in model::all(e.map()) {
        e.doc.select([item].into());
        for f in fields::fields(e.map(), &e.doc.sel) {
            let value = f.value.expect("a single item has values");
            // Setting what is there already changes nothing worth mentioning.
            let mut map = e.map().clone();
            fields::set(&mut map, &e.doc.sel, f.id, value);
            let now = fields::fields(&map, &e.doc.sel);
            for g in &now {
                let old = fields::fields(e.map(), &e.doc.sel);
                let old = old.iter().find(|o| o.id == g.id).unwrap();
                match (old.value, g.value) {
                    (Some(Value::Number(a)), Some(Value::Number(b))) => {
                        let off = (a - b).abs();
                        assert!(off < 0.01 || (off - 360.0).abs() < 0.01, "{item:?} {f:?} {g:?}")
                    }
                    (a, b) => assert_eq!(a, b, "{item:?} {f:?}"),
                }
            }
        }
        assert!(!fields::title(e.map(), &e.doc.sel).is_empty());
    }
    // Everything at once: only what they all have.
    e.select_all();
    let f = fields::fields(e.map(), &e.doc.sel);
    assert!(f.len() < 4 && f.iter().all(|f| f.value.is_none()), "{f:?}");
}

#[test]
fn every_choice_is_allowed() {
    // Whatever is picked in the panel, the map stays fine, except for how things are placed.
    let mut e = Editor::new(blank());
    for (i, m) in everything().filter(|m| *m != Make::Polygon).enumerate() {
        let at = vec2(-12.0 + (i % 6) as f32 * 5.0, -7.0 + (i / 6) as f32 * 2.0);
        e.take_tool(Tool::Make(m));
        click(&mut e, at, ALT);
    }
    for item in model::all(e.map()) {
        e.doc.select([item].into());
        for f in fields::fields(e.map(), &e.doc.sel) {
            let values = match f.kind {
                fields::Kind::Number { min, max, .. } => {
                    vec![Value::Number(min), Value::Number(max), Value::Number(f32::NAN)]
                }
                fields::Kind::Switch => vec![Value::Switch(true), Value::Switch(false)],
                fields::Kind::Choice(names) => (0..names.len()).map(Value::Choice).collect(),
            };
            for v in values {
                e.set(f.id, v);
                let bad: Vec<_> = problems(e.map())
                    .into_iter()
                    .filter(|p| {
                        let known = [
                            "outside",
                            "spawn",
                            "too fast",
                            "too far",
                            "together",
                            "apart",
                            "inside",
                            "between",
                            "reach",
                            "far",
                            "short",
                            "anchor",
                            "close",
                            "corner",
                            "it does nothing",
                        ];
                        !known.iter().any(|k| p.problem.contains(k))
                    })
                    .collect();
                assert!(bad.is_empty(), "{item:?} {f:?} {v:?}: {bad:?}");
                e.undo();
            }
        }
    }
}

#[test]
fn dragging_a_number_is_one_step() {
    let mut e = Editor::new(blank());
    e.doc.select([Item::Static(0)].into());
    for w in 10..20 {
        fields_set(&mut e, Id::Width, w as f32);
    }
    assert_eq!(e.doc.undo_depth(), 1);
    e.doc.pause();
    fields_set(&mut e, Id::Width, 30.0);
    fields_set(&mut e, Id::Angle, 10.0);
    assert_eq!(e.doc.undo_depth(), 3);
}

/// The mouse at a place on the map, or on a panel.
fn spot(at: Vec2, free: bool) -> Spot {
    Spot { at, reach: REACH, free }
}

#[test]
fn numbers_changed_one_after_the_other_are_undone_like_that() {
    let mut e = Editor::new(blank());
    e.doc.select([Item::Static(0)].into());
    let (mut hand, mut im) = (Hand::default(), Im::default());
    let (at, panel) = (v2(1700.0, 500.0), spot(vec2(0.0, 0.0), false));
    let mut widths = vec![];
    // Width twice, then its neighbours, which are about the same thing.
    let turns: [(Id, &[f32]); 5] = [
        (Id::Width, &[20.0, 17.0, 14.0]),
        (Id::Width, &[16.0, 21.0]),
        (Id::Height, &[1.0]),
        (Id::X, &[1.0, 2.0]),
        (Id::Y, &[1.0, 2.0]),
    ];
    for (id, values) in turns {
        widths.push(e.map().clone());
        hand.press(&mut e, &mut im, at, panel, PLAIN, false);
        for &v in values {
            hand.moved(&mut e, panel, PLAIN, false);
            fields_set(&mut e, id, v);
        }
        hand.release(&mut e, &mut im, at, panel, PLAIN);
        // The panel hears of it when it is drawn.
        fields_set(&mut e, id, values[values.len() - 1] + 0.5);
    }
    for before in widths.iter().rev() {
        assert!(e.undo());
        assert_eq!(e.map(), before);
    }
    assert!(!e.undo());
}

#[test]
fn nothing_sticks_to_the_mouse_after_a_test() {
    let mut e = workshop();
    let start = e.map().clone();
    let (mut hand, mut im) = (Hand::default(), Im::default());
    let (from, to, later) = (vec2(8.7, 2.2), vec2(6.0, 0.0), vec2(-3.0, -3.0));
    let at = v2(900.0, 500.0);
    hand.press(&mut e, &mut im, at, spot(from, true), PLAIN, false);
    hand.moved(&mut e, spot(to, true), PLAIN, false);
    assert!(e.busy() && *e.map() != start);
    // The game takes over, and the button is let go there.
    hand.let_go(&mut e, &mut im);
    let dropped = e.map().clone();
    assert!(!e.busy());
    hand.moved(&mut e, spot(later, true), PLAIN, false);
    assert_eq!(*e.map(), dropped);
    hand.press(&mut e, &mut im, at, spot(later, false), PLAIN, false);
    assert!(!e.busy());
    hand.release(&mut e, &mut im, at, spot(later, false), PLAIN);
    assert_eq!(*e.map(), dropped);
    assert!(e.undo());
    assert_eq!(*e.map(), start);

    // The same with the view, and with something on a panel.
    hand.pan(true, spot(from, true));
    hand.press(&mut e, &mut im, at, spot(from, false), PLAIN, false);
    hand.let_go(&mut e, &mut im);
    assert!(!hand.panning() && !im.holds());
}

#[test]
fn spawns_are_found() {
    for mirror in [false, true] {
        let mut e = Editor::new(maps::all().remove(2));
        e.mirror = mirror;
        e.doc.select((0..e.map().spawns.len()).map(Item::Spawn).collect());
        e.delete();
        assert!(!check(e.map()).playable());
        e.fill_spawns();
        assert_eq!(e.map().spawns.len(), 8);
        assert_eq!(validate(e.map()), Ok(()));
    }
}

#[test]
fn problems_point_at_their_cause() {
    let mut map = blank();
    map.statics.push(StaticDef::block(0.0, 0.0, 400.0, 1.0));
    map.spawns[3] = map.spawns[2];
    map.name = String::new();
    let report = check(&map);
    assert!(!report.playable());
    let of = |item: Item| report.notes.iter().find(|n| n.items.contains(&item));
    assert!(of(Item::Static(1)).is_some_and(|n| n.text.starts_with("Platform 2: ")));
    assert!(of(Item::Spawn(3)).is_some() || of(Item::Spawn(2)).is_some());
    assert!(report.notes.iter().any(|n| n.items.is_empty() && n.text.contains("name")));
    // Fixing them one after the other gets rid of all.
    map.name = "Fine".into();
    map.statics.pop();
    map.spawns[3] = vec2(0.0, 4.8);
    assert!(check(&map).playable(), "{:?}", check(&map));
    // Meters show what is over the limit.
    map.zones =
        vec![ZoneDef { kind: ZoneKind::Water, pos: vec2(0.0, 0.0), half: vec2(1.0, 1.0) }; 13];
    let meters = check(&map).meters;
    assert!(meters.iter().any(|m| m.name == "Zones" && m.used > m.max));
    assert_eq!(check(&map).playable(), validate(&map).is_ok());
}

struct Rng(u64);
impl Rng {
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (hi - lo) * ((self.0 >> 40) as f32 / (1u32 << 24) as f32)
    }
}

/// Random fumbling by somebody who knows all the shortcuts.
#[test]
fn nothing_goes_wrong_at_random() {
    for seed in 0..60u64 {
        let mut rng = Rng(seed * 7919 + 12345);
        let builtin = maps::all();
        let mut f = |lo: f32, hi: f32| rng.range(lo, hi);
        let start = match f(0.0, 3.0) as usize {
            0 => blank(),
            _ => builtin[f(0.0, builtin.len() as f32 - 0.01) as usize].clone(),
        };
        let mut e = Editor::new(start.clone());
        let makes: Vec<Make> = everything().collect();
        let links = [Link::Pin, Link::Rope, Link::Glue, Link::Wire];
        for _ in 0..60 {
            let a = vec2(f(-16.0, 16.0), f(-9.0, 9.0));
            let b = vec2(f(-16.0, 16.0), f(-9.0, 9.0));
            let mods =
                Mods { shift: f(0.0, 1.0) < 0.2, ctrl: f(0.0, 1.0) < 0.2, alt: f(0.0, 1.0) < 0.2 };
            match f(0.0, 22.0) as usize {
                0..=2 => {
                    e.take_tool(Tool::Make(makes[f(0.0, makes.len() as f32 - 0.01) as usize]));
                    drag(&mut e, a, b, mods);
                }
                3 => {
                    e.take_tool(Tool::Link(links[f(0.0, 3.99) as usize]));
                    drag(&mut e, a, b, mods);
                }
                4 | 5 => drag(&mut e, a, b, mods),
                6..=8 => {
                    let grips = e.grips(REACH);
                    if !grips.is_empty() {
                        let g = grips[f(0.0, grips.len() as f32 - 0.01) as usize];
                        e.press(g.at, REACH, mods, f(0.0, 1.0) < 0.2);
                        e.drag(a, REACH, mods);
                        if f(0.0, 1.0) < 0.1 {
                            e.escape();
                        }
                        e.release(b, REACH, mods);
                    }
                }
                9 | 10 => {
                    let all = model::all(e.map());
                    if !all.is_empty() {
                        let item = all[f(0.0, all.len() as f32 - 0.01) as usize];
                        e.escape();
                        e.doc.select(model::whole(e.map(), item));
                    }
                }
                11 => e.mirror = !e.mirror,
                12 => e.duplicate(),
                13 => {
                    e.copy();
                    e.paste(a);
                }
                14 => e.delete(),
                15 => e.flip(),
                16 => e.copy_across(),
                17 => e.turn_by(f(-1.0, 1.0)),
                18 => {
                    let fields = fields::fields(e.map(), &e.doc.sel);
                    if !fields.is_empty() {
                        let field = fields[f(0.0, fields.len() as f32 - 0.01) as usize];
                        let value = match field.kind {
                            fields::Kind::Number { min, max, .. } => Value::Number(f(min, max)),
                            fields::Kind::Switch => Value::Switch(f(0.0, 1.0) < 0.5),
                            fields::Kind::Choice(n) => {
                                Value::Choice(f(0.0, n.len() as f32 - 0.01) as usize)
                            }
                        };
                        e.set(field.id, value);
                    }
                }
                19 => {
                    e.undo();
                }
                20 => e.symmetric(f(0.0, 1.0) < 0.5),
                _ => e.nudge(vec2(f(-0.5, 0.5), 0.1)),
            }
            // Joints never point at nothing, and shapes stay shapes.
            let mut tidy = e.map().clone();
            model::sanitize(&mut tidy);
            assert_eq!(tidy.joints.len(), e.map().joints.len(), "seed {seed}");
            assert!(e.doc.sel.iter().all(|i| model::exists(e.map(), *i)));
            assert_eq!(tidy.plates, e.map().plates, "seed {seed}");
            assert_eq!(model::surplus(e.map()), 0, "seed {seed}");
            check(e.map());
            if validate(e.map()).is_ok() {
                let code = encode_share(e.map());
                assert_eq!(decode_share(&code).as_ref(), Ok(e.map()), "seed {seed}");
                assert_eq!(tidy, *e.map(), "seed {seed}");
            }
        }
        // All the way back, and forth again.
        while e.redo() {}
        let last = e.map().clone();
        while e.undo() {}
        assert!(*e.map() == start, "seed {seed}");
        while e.redo() {}
        assert!(*e.map() == last, "seed {seed}");
    }
}

#[test]
fn unknown_maps_are_made_fit() {
    let bad = f32::NAN;
    let mut map = maps::all().remove(2);
    map.name = "a\u{202e}b\nc".into();
    map.half_size = vec2(bad, 1e30);
    map.statics[0].shape = Shape::Poly { points: vec![vec2(bad, 0.0); 40] };
    map.statics[1].motion =
        Some(MotionDef { offset: vec2(bad, 1e9), period: -1.0, phase: bad, spin: bad });
    map.props[0].pos = vec2(f32::INFINITY, bad);
    map.joints[0].b = BodyRef::Prop(999);
    map.spawns = vec![vec2(bad, bad); 5000];
    model::sanitize(&mut map);
    assert_eq!(map.name, "abc");
    assert!(map.spawns.len() < 100);
    // Everything can be looked at.
    for item in model::all(&map) {
        for p in model::outline(&map, item) {
            assert!(p.x.abs() < 200.0 && p.y.abs() < 200.0);
        }
        fields::fields(&map, &[item].into());
    }
    check(&map);
    // Fine ones are left alone.
    for map in maps::all() {
        let mut same = map.clone();
        model::sanitize(&mut same);
        assert_eq!(same, map);
    }
}

#[test]
fn small_shapes_stay_as_they_are() {
    let mut rng = Rng(77);
    let mut small = 0;
    for i in 0..4000 {
        // Wedges first, then anything.
        let points = if i < 60 {
            let (w, h) = (0.1 + (i % 10) as f32 * 0.05, 0.1 + (i / 10) as f32 * 0.05);
            vec![vec2(-w / 2.0, h / 2.0), vec2(w / 2.0, -h / 2.0), vec2(w / 2.0, h / 2.0)]
        } else {
            let mut to = |r: f32| rng.range(-r, r);
            let r = to(0.3).abs() + 0.02;
            let n = 3 + i % 4;
            let points: Vec<Vec2> = (0..n).map(|_| vec2(to(r), to(r))).collect();
            if i % 2 == 0 { model::hull(&points) } else { points }
        };
        let mut map = blank();
        let shape = Shape::Poly { points };
        map.statics.push(StaticDef::new(shape.clone(), vec2(3.0, 0.0)));
        map.props.push(PropDef::new(PropKind::Crate, shape.clone(), vec2(-3.0, 0.0)));
        map.hazards.push(HazardDef {
            kind: HazardKind::Spikes,
            shape,
            pos: vec2(0.0, 7.0),
            rot: 0.0,
            damage_per_second: 10.0,
            knockback: 1.0,
            motion: None,
        });
        let mut tidy = map.clone();
        model::sanitize(&mut tidy);
        if validate(&map).is_ok() {
            small += 1;
            assert_eq!(tidy, map);
        }
        // What cannot stay as it is does not get in the way.
        let (lo, hi) = model::bounds(&model::outline(&tidy, Item::Static(1)));
        assert!(hi.x - lo.x < 0.75 && hi.y - lo.y < 0.75, "{:?}", tidy.statics[1].shape);
        assert_eq!(tidy.statics.len(), 2);
    }
    assert!(small > 500, "{small}");
}

#[test]
fn flipping_keeps_wires_and_portals() {
    let mut e = workshop();
    let (doors, button) = (e.map().plates[0].doors.clone(), Item::Plate(0));
    let door = Item::Static(doors[0].piece as usize);
    for item in [button, door] {
        for mirror in [false, true] {
            e.mirror = mirror;
            e.doc.select([item].into());
            e.apply(None, &[item].into(), |m, i| fields::set(m, i, Id::Angle, Value::Number(20.0)));
            let was = model::pose(e.map(), item);
            e.flip();
            assert_eq!(e.say.take(), None);
            let (pos, rot) = model::pose(e.map(), item);
            assert!(near(pos, was.0) && (rot + was.1).abs() < 1e-4 && rot != 0.0);
            let now = &e.map().plates[0].doors;
            assert_eq!((now.len(), now[0].piece), (doors.len(), doors[0].piece));
            // A platform takes its way with it.
            let way = if item == door { -1.0 } else { 1.0 };
            assert!(near(now[0].offset, vec2(doors[0].offset.x * way, doors[0].offset.y)));
            assert_eq!(e.doc.sel, [item].into());
            assert!(e.undo() && e.undo());
        }
    }
    e.mirror = false;

    // One end of a portal turns around where it is, and the other end stays out of it.
    let mut e = Editor::new(blank());
    make(&mut e, Make::Portals, vec2(-3.0, 0.0), vec2(-3.0, 0.0));
    let ends = e.map().portals[0].ends;
    e.doc.select([Item::End(0, 0)].into());
    e.flip();
    let now = e.map().portals[0].ends;
    assert!(now[1] == ends[1] && near(now[0].pos, ends[0].pos));
    assert!(model::wrap(now[0].facing - std::f32::consts::PI + ends[0].facing).abs() < 1e-3);
    // Both change places.
    e.undo();
    e.doc.select([Item::End(0, 0), Item::End(0, 1)].into());
    e.flip();
    let now = e.map().portals[0].ends;
    assert!(near(now[0].pos, ends[1].pos) && near(now[1].pos, ends[0].pos));

    // A pin by itself is not deleted.
    let mut e = Editor::new(blank());
    make(&mut e, Make::Bridge, vec2(-9.0, -3.0), vec2(-3.0, -3.0));
    let before = e.map().clone();
    e.doc.select([Item::Joint(0)].into());
    e.flip();
    assert!(e.say.take().is_some() && *e.map() == before);
}

#[test]
fn flipping_contraptions() {
    for map in maps::all() {
        for i in 0..map.props.len() {
            for mirror in [false, true] {
                let mut e = Editor::new(map.clone());
                e.mirror = mirror;
                let sel = model::whole(&map, Item::Prop(i));
                e.doc.select(sel.clone());
                e.flip();
                assert_eq!(e.say.take(), None);
                assert_eq!(e.map().joints.len(), map.joints.len());
                let bad = problems(e.map());
                let joints = bad.iter().any(|b| matches!(b.part, maps::MapPart::Joint(_)));
                assert!(!joints, "{} {i} {mirror}: {bad:?}", map.name);
                if !mirror {
                    let span = |m: &MapDef| model::bounds_of(m, &sel).unwrap();
                    assert!(near(span(&map).0, span(e.map()).0));
                }
            }
        }
    }
}

#[test]
fn everything_moves_with_both_sides_at_once() {
    for map in maps::all() {
        let mut e = Editor::new(map.clone());
        e.mirror = true;
        e.select_all();
        e.nudge(vec2(-0.2, 0.0));
        let bad = problems(e.map());
        let joints = bad.iter().any(|b| matches!(b.part, maps::MapPart::Joint(_)));
        assert!(!joints, "{}: {bad:?}", map.name);
    }
}

#[test]
fn no_more_than_can_be_saved() {
    let mut e = Editor::new(blank());
    make(&mut e, Make::Bridge, vec2(-9.0, -3.0), vec2(-3.0, -3.0));
    let full = |e: &Editor| {
        let mut same = e.map().clone();
        model::sanitize(&mut same);
        assert_eq!(same, *e.map());
        e.map().props.len()
    };
    // By every way that there is.
    for way in 0..6 {
        let mut last = 0;
        for i in 0.. {
            assert!(i < 1000);
            e.doc.select(model::whole(e.map(), Item::Prop(0)));
            match way {
                0 => e.duplicate(),
                1 => {
                    e.copy();
                    e.paste(vec2(i as f32 * 0.1, 0.0));
                }
                2 => {
                    e.doc.select([Item::Prop(0)].into());
                    e.nudge(vec2(0.1, 0.0));
                    e.copy_across();
                }
                3 => make(&mut e, Make::Crate, vec2(0.0, -6.0), vec2(1.0, -5.0)),
                4 => {
                    let at = e.map().props[0].pos;
                    drag(&mut e, at, vec2(i as f32 * 0.1, 0.0), CTRL);
                }
                _ => {
                    e.take_tool(Tool::Link(Link::Pin));
                    let at = e.map().props[0].pos;
                    click(&mut e, at, PLAIN);
                }
            }
            full(&e);
            assert!(!e.busy());
            if e.say.take().is_some() {
                break;
            }
            let now = e.map().props.len() + e.map().joints.len();
            assert!(now > last, "way {way}");
            last = now;
        }
        assert!(e.map().props.len() * 2 + e.map().joints.len() > 150, "way {way}");
        while e.undo() {}
        while e.redo() && e.map().props.is_empty() {}
    }
    // Neither do both sides together.
    let mut e = Editor::new(blank());
    let mut map = e.map().clone();
    map.props = vec![PropDef::new(PropKind::Crate, Shape::rect(1.0, 1.0), vec2(-5.0, 0.0)); 100];
    e.doc.change(None, map);
    e.symmetric(true);
    assert!(e.say.take().is_some());
    assert_eq!(full(&e), 100);
    // What is there already can still be changed, and removed.
    e.doc.select([Item::Prop(3)].into());
    e.nudge(vec2(0.5, 0.0));
    e.delete();
    assert_eq!((full(&e), e.say.take()), (99, None));
}

#[test]
fn blocked_spawns_find_other_places() {
    let mut e = Editor::new(palette::blank());
    let at = e.map().spawns[0];
    let mut map = e.map().clone();
    model::insert(&mut map, &Make::Crate.draft(e.map(), at, at, false));
    e.doc.change(None, map);
    let bad = check(e.map()).first_error().expect("it is blocked").items.clone();
    e.replace_spawns(&bad);
    assert!(check(e.map()).playable());
    assert_eq!(e.map().spawns.len(), palette::blank().spawns.len());
}

/// A map with one of each kind of machine, clicked and dragged together.
fn workshop() -> Editor {
    let mut e = Editor::new(blank());
    make(&mut e, Make::Laser, vec2(-6.0, -4.0), vec2(6.0, -4.0));
    make(&mut e, Make::Cannon, vec2(-11.0, 4.5), vec2(-9.5, 3.0));
    make(&mut e, Make::Magnet, vec2(0.0, -7.0), vec2(4.0, -7.0));
    make(&mut e, Make::Breakable, vec2(8.0, 3.0), vec2(9.5, 1.5));
    make(&mut e, Make::Button, vec2(2.5, 5.2), vec2(2.0, 1.0));
    e
}

#[test]
fn machines_are_placed_and_shared() {
    let e = workshop();
    let map = e.map();
    let (b, c) = (map.beams[0], map.cannons[0]);
    assert_eq!((b.from, b.to), (vec2(-6.0, -4.0), vec2(6.0, -4.0)));
    assert!(near(c.pos, vec2(-11.0, 4.5)) && (c.facing + 0.785).abs() < 0.01, "{c:?}");
    assert_eq!((map.magnets[0].pos, map.magnets[0].radius), (vec2(0.0, -7.0), 4.0));
    assert!(map.statics[1].brick.is_some());
    // The button lies on the floor, and has something to do.
    let p = &map.plates[0];
    assert!((p.pos.y + p.half.y - 5.5).abs() < 0.02, "{p:?}");
    assert_eq!(p.doors[0].piece, 2);
    assert_eq!(validate_fully(map), Ok(()));
    let code = encode_share(map);
    assert_eq!(decode_share(&code).as_ref(), Ok(map));
    let title = |i: Item| fields::title(map, &[i].into());
    assert_eq!(title(Item::Static(1)), "Breakable block 2");
    assert_eq!(title(Item::Static(2)), "Door 3");
    assert_eq!(title(Item::Beam(0)), "Laser 1");
}

#[test]
fn machines_have_handles() {
    let mut e = workshop();
    // A click on it selects it; an end can be dragged.
    click(&mut e, vec2(2.0, -4.0), PLAIN);
    assert_eq!(e.doc.sel, [Item::Beam(0)].into());
    drag(&mut e, vec2(6.0, -4.0), vec2(6.0, -1.0), PLAIN);
    assert_eq!((e.map().beams[0].from, e.map().beams[0].to), (vec2(-6.0, -4.0), vec2(6.0, -1.0)));
    // As a whole, too.
    drag(&mut e, vec2(0.0, -2.5), vec2(0.0, -3.5), PLAIN);
    assert!(near(e.map().beams[0].from, vec2(-6.0, -5.0)), "{:?}", e.map().beams[0]);

    click(&mut e, vec2(-11.0, 4.5), PLAIN);
    assert_eq!(e.doc.sel, [Item::Cannon(0)].into());
    let aim = e.grips(REACH)[0];
    assert_eq!(aim.handle, Handle::Aim);
    drag(&mut e, aim.at, vec2(-11.0, 0.5), PLAIN);
    let c = e.map().cannons[0];
    assert!((c.facing + std::f32::consts::FRAC_PI_2).abs() < 0.01 && c.power == 25.0, "{c:?}");

    e.doc.select([Item::Magnet(0)].into());
    drag(&mut e, vec2(4.0, -7.0), vec2(6.0, -7.0), PLAIN);
    assert_eq!(e.map().magnets[0].radius, 6.0);

    // Where a door goes can be set at the door and at the button, and takes the time it needs.
    for (item, handle) in [(Item::Static(2), Handle::Travel), (Item::Plate(0), Handle::Door(0))] {
        e.doc.select([item].into());
        let grip = *e.grips(REACH).iter().find(|g| g.handle == handle).expect("a handle");
        drag(&mut e, grip.at, vec2(2.0, -8.0), PLAIN);
        let p = &e.map().plates[0];
        assert_eq!(p.doors[0].offset, vec2(0.0, -9.0), "{handle:?}");
        assert!(p.travel > 0.8);
        assert_eq!(validate(e.map()), Ok(()));
        assert!(e.undo());
    }
}

#[test]
fn wires() {
    let mut e = workshop();
    make(&mut e, Make::Block, vec2(-6.0, 5.5), vec2(-5.5, 2.5));
    let button = e.map().plates[0].pos;
    let door = Item::Static(3);
    let wire = |e: &mut Editor, to: Vec2| {
        e.take_tool(Tool::Link(Link::Wire));
        drag(e, button, to, PLAIN);
    };
    wire(&mut e, vec2(-5.75, 4.0));
    assert_eq!(e.doc.sel, [door].into());
    let doors = &e.map().plates[0].doors;
    assert_eq!((doors[1].piece, doors[1].offset), (3, vec2(0.0, -3.0)));
    assert_eq!(validate(e.map()), Ok(()));
    // A door has no motion of its own.
    let f = fields::fields(e.map(), &e.doc.sel);
    assert!(f.iter().any(|f| f.id == Id::DoorY));
    assert!(!f.iter().any(|f| [Id::Travels, Id::Crumbles, Id::Breaks].contains(&f.id)));
    // Once more to let go, or by the switch.
    wire(&mut e, vec2(-5.75, 4.0));
    assert_eq!(e.map().plates[0].doors.len(), 1);
    e.undo();
    e.doc.select([door].into());
    e.set(Id::Wired, Value::Switch(false));
    assert_eq!(e.map().plates[0].doors.len(), 1);
    e.undo();
    // What breaks cannot be a door, nor can the sky.
    for to in [vec2(8.7, 2.2), vec2(-10.0, -8.0)] {
        wire(&mut e, to);
        assert!(e.say.take().is_some());
        assert_eq!(e.map().plates[0].doors.len(), 2);
    }
    e.take_tool(Tool::Select);
    // Platforms move up in the list when another one goes.
    e.doc.select([Item::Static(1), Item::Static(2)].into());
    e.delete();
    let doors = &e.map().plates[0].doors;
    assert_eq!((doors.len(), doors[0].piece), (1, 1));
    // A button with nothing to do is reported.
    e.doc.select([Item::Static(1)].into());
    e.delete();
    let report = check(e.map());
    assert!(report.first_error().is_some_and(|n| n.items.contains(&Item::Plate(0))));
}

#[test]
fn machines_on_both_sides() {
    let mut e = Editor::new(blank());
    e.mirror = true;
    make(&mut e, Make::Button, vec2(-9.0, 5.2), vec2(-6.0, 1.0));
    make(&mut e, Make::Cannon, vec2(-11.0, 4.5), vec2(-9.5, 3.0));
    make(&mut e, Make::Laser, vec2(-12.0, -5.0), vec2(-6.0, -5.0));
    make(&mut e, Make::Magnet, vec2(-5.0, -2.0), vec2(-3.0, -2.0));
    let map = e.map();
    assert_eq!(
        (map.plates.len(), map.cannons.len(), map.beams.len(), map.magnets.len()),
        (2, 2, 2, 2)
    );
    assert!(symmetric(map));
    assert_eq!(map.plates[1].doors[0].piece, 2);
    // Where one door goes, so does the other.
    e.doc.select([Item::Static(1)].into());
    fields_set(&mut e, Id::DoorY, 4.0);
    let offset = |e: &Editor, i: usize| e.map().plates[i].doors[0].offset;
    let (a, b) = (offset(&e, 0), offset(&e, 1));
    assert!(a.y == -4.0 && b == vec2(-a.x, a.y), "{a:?} {b:?}");
    // A copy of both parts is as good as the original, and does not touch it.
    e.mirror = false;
    e.doc.select([Item::Static(1), Item::Plate(0)].into());
    e.duplicate();
    let p = &e.map().plates[2];
    assert_eq!((p.doors.len(), p.doors[0].piece), (1, 3));
    assert_eq!(validate(e.map()), Ok(()));
    // Turned as a whole, the door still leaves in the same way.
    let before = e.map().plates[2].doors[0].offset;
    e.turn_by(std::f32::consts::FRAC_PI_2);
    assert!(near(e.map().plates[2].doors[0].offset, before.rotated(std::f32::consts::FRAC_PI_2)));
}
