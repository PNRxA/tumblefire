//! Many things to choose from, in one control: only what is visible gets drawn, however many there
//! are, and it scrolls by itself.
//!
//! For Godot, it is one button that has the focus as a whole. Moving about inside is done here;
//! moves beyond an edge are left to Godot, and get to whatever is next to it.

use super::kit::*;
use super::{Action, Ctx};
use godot::classes::{Button, Control, Input, InputEvent, InputEventJoypadMotion};
use godot::classes::{InputEventMouseButton, InputEventMouseMotion};
use godot::global::MouseButton;
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Seconds until a held direction repeats, and between repetitions.
const HOLD: f32 = 0.36;
const REPEAT: f32 = 0.08;
/// For focus rings.
const PAD: f32 = 10.0;
/// Width of the scroll bar and what is around it.
const BAR: f32 = 22.0;

#[derive(Clone, Copy)]
pub struct Spec {
    pub columns: usize,
    /// Height of a cell; the width follows from the columns.
    pub height: f32,
    pub gap: f32,
}

#[derive(Default)]
pub struct State {
    pub selected: usize,
    /// Under the mouse.
    pub hover: Option<usize>,
    scroll: f32,
    target: f32,
    count: usize,
    /// The direction being held, and for how long.
    held: Option<(usize, f32)>,
    dragging: bool,
    /// Shows the selected one at once.
    jump: bool,
}

/// How to draw a cell.
#[derive(Clone, Copy)]
pub struct Look {
    pub hot: bool,
    pub selected: bool,
}

#[derive(Clone)]
pub struct Grid {
    pub node: Gd<Button>,
    pub state: Rc<RefCell<State>>,
}

const MOVES: [(&str, i32, i32); 4] =
    [("ui_left", -1, 0), ("ui_right", 1, 0), ("ui_up", 0, -1), ("ui_down", 0, 1)];

/// `None` if that would leave the grid.
fn step(selected: usize, count: usize, columns: usize, dx: i32, dy: i32) -> Option<usize> {
    let (col, row) = ((selected % columns) as i32, (selected / columns) as i32);
    let rows = count.div_ceil(columns) as i32;
    let (x, y) = (col + dx, row + dy);
    if count == 0 || !(0..columns as i32).contains(&x) || !(0..rows).contains(&y) {
        return None;
    }
    let to = y as usize * columns + x as usize;
    // The last row may be short: go to its end, but not sideways out of it.
    if to < count { Some(to) } else { (dy != 0).then_some(count - 1) }
}

impl Grid {
    /// `count` is asked every frame. `choose` gets presses, `cell` draws at the origin.
    pub fn new(
        ctx: &Ctx,
        parent: &Gd<Control>,
        r: Rect2,
        spec: Spec,
        count: impl Fn() -> usize + 'static,
        mut choose: impl FnMut(usize) + 'static,
        mut cell: impl FnMut(&mut Pen, usize, V2, Look) + 'static,
    ) -> Self {
        let state = Rc::new(RefCell::new(State::default()));
        let s = state.clone();
        let mut node = bare_button(ctx, parent, r, ("", ""), move || {
            let mut s = s.borrow_mut();
            if s.dragging {
                return;
            }
            if !nav() {
                let Some(hover) = s.hover else { return };
                s.selected = hover;
            }
            let (i, count) = (s.selected, s.count);
            drop(s);
            if i < count {
                choose(i);
            }
        });
        node.set_clip_contents(true);
        let size = v2(
            (r.size.x - 2.0 * PAD - BAR + spec.gap) / spec.columns as f32 - spec.gap,
            spec.height,
        );
        let pitch = size + v2(spec.gap, spec.gap);
        let room = (spec.columns, pitch.y, r.size.y);

        // Keys, buttons and the wheel.
        let (s, c, mut me) = (state.clone(), ctx.clone(), node.clone());
        node.signals().gui_input().connect(move |event: Gd<InputEvent>| {
            let mut s = s.borrow_mut();
            if let Ok(e) = event.clone().try_cast::<InputEventMouseButton>() {
                let index = e.get_button_index();
                if index == MouseButton::WHEEL_UP || index == MouseButton::WHEEL_DOWN {
                    let d = if index == MouseButton::WHEEL_UP { -1.0 } else { 1.0 };
                    if e.is_pressed() {
                        s.target += d * pitch.y * 0.75;
                        me.accept_event();
                    }
                } else if index == MouseButton::LEFT {
                    s.dragging = e.is_pressed() && e.get_position().x > r.size.x - BAR;
                    // A click counts where it is, even if the mouse has not moved before.
                    let under = under(e.get_position(), s.scroll, size, pitch, spec.columns);
                    if let Some(i) = under.filter(|&i| e.is_pressed() && i < s.count) {
                        s.hover = Some(i);
                        s.selected = i;
                    }
                }
                return;
            }
            if let Ok(e) = event.clone().try_cast::<InputEventMouseMotion>() {
                if s.dragging {
                    let rows = s.count.div_ceil(spec.columns) as f32 * pitch.y;
                    s.target += e.get_relative().y * rows / r.size.y;
                    s.scroll = s.target;
                }
                return;
            }
            // Sticks report every small change.
            let stick = event.clone().try_cast::<InputEventJoypadMotion>().is_ok();
            let input = Input::singleton();
            for (i, (action, dx, dy)) in MOVES.into_iter().enumerate() {
                let hit = match stick {
                    true => event.is_action(action) && input.is_action_just_pressed(action),
                    false => event.is_action_pressed_ex(action).allow_echo(true).done(),
                };
                if !hit {
                    continue;
                }
                if let Some(to) = step(s.selected, s.count, spec.columns, dx, dy) {
                    s.selected = to;
                    let echo = event.is_echo();
                    s.held = (!echo && stick || is_button(&event)).then_some((i, 0.0));
                    s.show_selected(room);
                    c.act(Action::Sound("ui_hover"));
                    me.accept_event();
                }
                return;
            }
            for (action, d) in [("ui_page_up", -1), ("ui_page_down", 1)] {
                if event.is_action_pressed_ex(action).allow_echo(true).done() {
                    let rows = (r.size.y / pitch.y) as i32;
                    let to = s.selected as i32 + d * rows * spec.columns as i32;
                    s.selected = to.clamp(0, s.count.max(1) as i32 - 1) as usize;
                    s.show_selected(room);
                    me.accept_event();
                }
            }
        });

        let (s, c, me) = (state.clone(), ctx.clone(), node.clone());
        drawn(ctx, &node, move |pen| {
            let n = count();
            let mut st = s.borrow_mut();
            st.count = n;
            st.selected = st.selected.min(n.saturating_sub(1));
            st.repeat(&c, &me, room);
            if std::mem::take(&mut st.jump) {
                st.show_selected(room);
                st.scroll = st.target;
            }
            let height = n.div_ceil(spec.columns) as f32 * pitch.y - spec.gap + 2.0 * PAD;
            st.target = st.target.min(height - r.size.y).max(0.0);
            let target = st.target;
            ease_to(&mut st.scroll, target, 18.0);
            if (st.scroll - target).abs() < 0.5 {
                st.scroll = target;
            }
            let mouse = me.get_local_mouse_position();
            let hover = under(mouse, st.scroll, size, pitch, spec.columns)
                .filter(|&i| i < n && me.is_hovered() && !nav());
            if hover.is_some() && hover != st.hover {
                c.act(Action::Sound("ui_hover"));
            }
            st.hover = hover;
            let (selected, scroll, focus) = (st.selected, st.scroll, focused(&me));
            // The cells may want to look at it.
            drop(st);

            let first = (((scroll - PAD) / pitch.y).floor().max(0.0)) as usize;
            let last = ((scroll + r.size.y) / pitch.y).ceil() as usize;
            for i in first * spec.columns..(last * spec.columns).min(n) {
                let (col, row) = (i % spec.columns, i / spec.columns);
                let at = v2(PAD + col as f32 * pitch.x, PAD + row as f32 * pitch.y - scroll);
                let look = Look { hot: hover == Some(i), selected: i == selected };
                pen.at(at, 0.0, V2::ONE, |pen| {
                    cell(pen, i, size, look);
                    if look.selected && focus {
                        let ring = Rect2::new(V2::ZERO, size).grow(5.0);
                        pen.focus_ring(ring.grow(-4.0));
                    }
                });
            }
            if height > r.size.y + 1.0 {
                let share = r.size.y / height;
                let track = r.size.y - 12.0;
                let y = 6.0 + track * scroll / height;
                let x = r.size.x - 13.0;
                pen.fill(rect(x, 6.0, 10.0, track), rgb(INK));
                pen.fill(rect(x + 1.0, y, 8.0, track * share), rgb(PAPER_EDGE));
            }
        });
        Self { node, state }
    }

    /// The one to say more about: under the mouse, or else selected.
    pub fn current(&self) -> usize {
        let s = self.state.borrow();
        s.hover.unwrap_or(s.selected)
    }
    /// Something else is in it now.
    pub fn rewind(&self) {
        let mut s = self.state.borrow_mut();
        (s.selected, s.target) = (0, 0.0);
    }
    /// Something else is in it now, and this is the one that matters.
    pub fn go_to(&self, i: usize) {
        let mut s = self.state.borrow_mut();
        (s.selected, s.target, s.jump) = (i, 0.0, true);
    }
}

fn is_button(event: &Gd<InputEvent>) -> bool {
    event.clone().try_cast::<godot::classes::InputEventJoypadButton>().is_ok()
}

impl State {
    /// `size`: columns, distance between rows, height of the control.
    fn show_selected(&mut self, (columns, pitch, height): (usize, f32, f32)) {
        let top = (self.selected / columns) as f32 * pitch;
        let lowest = top + pitch + 2.0 * PAD - height;
        self.target = self.target.min(top).max(lowest).max(0.0);
    }

    /// Goes on while a direction is held on a gamepad. (Keyboards repeat by themselves.)
    fn repeat(&mut self, ctx: &Ctx, me: &Gd<Button>, size: (usize, f32, f32)) {
        let Some((i, age)) = &mut self.held else { return };
        let (action, dx, dy) = MOVES[*i];
        if !me.has_focus() || !Input::singleton().is_action_pressed(action) {
            self.held = None;
            return;
        }
        *age += dt();
        if *age > HOLD {
            *age -= REPEAT;
            if let Some(to) = step(self.selected, self.count, size.0, dx, dy) {
                self.selected = to;
                self.show_selected(size);
                ctx.act(Action::Sound("ui_hover"));
            }
        }
    }
}

/// The cell at a place in the grid, none between two of them.
fn under(at: V2, scroll: f32, size: V2, pitch: V2, columns: usize) -> Option<usize> {
    let at = at + v2(-PAD, scroll - PAD);
    let (x, y) = ((at.x / pitch.x).floor(), (at.y / pitch.y).floor());
    let inside = (0.0..columns as f32).contains(&x)
        && y >= 0.0
        && at.x - x * pitch.x <= size.x
        && at.y - y * pitch.y <= size.y;
    inside.then_some(y as usize * columns + x as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stay_inside() {
        // 0 1 2 3
        // 4 5
        let go = |from, dx, dy| step(from, 6, 4, dx, dy);
        assert_eq!((go(0, 1, 0), go(3, 1, 0), go(0, -1, 0)), (Some(1), None, None));
        assert_eq!((go(1, 0, 1), go(3, 0, 1), go(5, 0, 1)), (Some(5), Some(5), None));
        assert_eq!((go(5, 1, 0), go(4, 0, -1), go(2, 0, -1)), (None, Some(0), None));
        assert_eq!(step(0, 0, 4, 1, 0), None);
    }

    #[test]
    fn scrolls_only_as_far_as_needed() {
        let size = (4, 100.0, 320.0);
        let mut s = State { count: 40, ..Default::default() };
        for (selected, target) in
            [(4, 0.0), (8, 0.0), (12, 100.0), (8, 100.0), (4, 100.0), (0, 0.0)]
        {
            s.selected = selected;
            s.show_selected(size);
            assert_eq!(s.target, target, "{selected}");
        }
    }

    #[test]
    fn finds_the_cell_under_the_mouse() {
        let (size, pitch) = (v2(100.0, 50.0), v2(110.0, 60.0));
        let at = |x: f32, y: f32, scroll| under(v2(PAD + x, PAD + y), scroll, size, pitch, 3);
        assert_eq!(at(5.0, 5.0, 0.0), Some(0));
        assert_eq!(at(225.0, 5.0, 60.0), Some(5));
        assert_eq!(at(105.0, 5.0, 0.0), None, "between two");
        assert_eq!(at(335.0, 5.0, 0.0), None, "to the right of all");
        assert_eq!(at(5.0, -5.0, 0.0), None);
    }
}
