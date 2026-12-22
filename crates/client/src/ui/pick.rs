//! Choosing a card: full screen between rounds, or a panel at the side while fighting. For one
//! person; [`super::couch`] is for several.

use super::couch::{key_cap, timer};
use super::hud::cards_spot;
use super::kit::*;
use super::state::{HudState, Offer};
use super::{Action, Ctx, Shared, cards};
use crate::controls::{Deed, Kind};
use godot::classes::control::{FocusMode, MouseFilter};
use godot::classes::{Button, Control, Input};
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::rc::Rc;
use tumblefire_core::protocol::PlayerId;

const MAX_CARDS: usize = 5;
/// Seconds for the chosen card to reach the scoreboard.
const LEAVE_TIME: f32 = 0.6;
/// Ignore input this long after cards appear: people are still mashing buttons.
const GRACE: f64 = 0.7;

/// What is on screen. Lags behind the real offer, so that cards can leave gracefully.
#[derive(Clone)]
struct Shown {
    offer: Offer,
    full: bool,
    /// How long the cards have been leaving, and where the chosen one goes.
    leaving: Option<f32>,
    destination: V2,
}

pub struct PickView {
    shown: Rc<RefCell<Option<Shown>>>,
    heading: Gd<Control>,
    buttons: Vec<Gd<Button>>,
    /// Offer and layout that the buttons are arranged for.
    arranged: Option<(u16, bool)>,
}

const SIDE: Rect2 = rect(W - 448.0, 440.0, 428.0, 452.0);

fn place_of(i: usize, n: usize, full: bool) -> Rect2 {
    if full {
        let step = (1720.0 / n as f32).min(410.0);
        let x = W / 2.0 + (i as f32 - (n - 1) as f32 / 2.0) * step;
        Rect2::new(v2(x, 592.0) - cards::CARD / 2.0, cards::CARD)
    } else {
        let h = 340.0 / n as f32;
        rect(
            SIDE.position.x + 16.0,
            SIDE.position.y + 62.0 + i as f32 * h,
            SIDE.size.x - 32.0,
            h - 10.0,
        )
    }
}

/// Whether the panel at the side covers the player's own blob, who would like to see it.
fn behind_panel(hud: &HudState) -> bool {
    let Some(me) = hud.locals.first().and_then(|l| hud.states.get(&l.id)).filter(|p| p.alive())
    else {
        return false;
    };
    let at = me.pos.get();
    // All maps are as wide as the screen.
    let at = v2(W / 2.0 + at.x * W / 32.0, H / 2.0 + at.y * W / 32.0);
    SIDE.grow(50.0).contains_point(at)
}

impl PickView {
    pub fn new(ctx: &Ctx, root: &Gd<Control>) -> Self {
        let shown: Rc<RefCell<Option<Shown>>> = Rc::default();
        let s = shown.clone();
        let c = ctx.clone();
        // How see-through the panel at the side is.
        let solid = Rc::new(Cell::new(1.0f32));
        let shade = solid.clone();
        let heading = sketch(ctx, root, rect(0.0, 0.0, W, H), move |pen| {
            if let Some(shown) = &*s.borrow() {
                let shared = c.shared.borrow();
                let mut alpha = shade.get();
                let hidden = shared.hud.as_ref().is_some_and(behind_panel);
                ease_to(&mut alpha, if hidden && !shown.full { 0.4 } else { 1.0 }, 10.0);
                shade.set(alpha);
                if shown.full {
                    heading_full(pen, shown)
                } else {
                    pen.faded(alpha, |pen| heading_side(pen, shown, &shared))
                }
            }
        });
        let buttons = (0..MAX_CARDS)
            .map(|i| {
                let c = ctx.clone();
                let sounds = ("card_hover", "");
                let mut b = bare_button(ctx, root, rect(0.0, 0.0, 10.0, 10.0), sounds, move || {
                    c.act(Action::Pick(i));
                });
                b.set_visible(false);
                let (s, me) = (shown.clone(), b.clone());
                let (c, solid) = (ctx.clone(), solid.clone());
                let (mut hover, mut tilt) = (0.0, 0.0);
                drawn(ctx, &b, move |pen| {
                    let shown = s.borrow();
                    let Some(shown) = shown.as_ref().filter(|s| i < s.offer.offer.cards.len())
                    else {
                        return;
                    };
                    let hot = (me.is_hovered() || focused(&me)) && shown.offer.chosen.is_none();
                    ease_to(&mut hover, hot as u8 as f32, 16.0);
                    let size = me.get_size();
                    let mouse = me.get_local_mouse_position();
                    let lean = if me.is_hovered() { (mouse.x / size.x - 0.5) * 0.12 } else { 0.0 };
                    ease_to(&mut tilt, lean, 12.0);
                    let id = shown.offer.offer.cards[i];
                    let owned = {
                        let shared = c.shared.borrow();
                        let me = shared.hud.as_ref().and_then(|h| h.me(None));
                        let n = me.map_or(0, |r| r.cards.iter().filter(|&&c| c == id).count());
                        // Once it is yours, the card on its way out must not count itself.
                        let chosen = shown.offer.chosen.is_some_and(|(c, _)| c as usize == i);
                        n.saturating_sub((chosen && shown.leaving.is_some()) as usize)
                    };
                    let card = Card { i, hover, tilt, owned, focus: focused(&me) };
                    let shared = c.shared.borrow();
                    if shown.full {
                        draw_full(pen, shown, card, &shared)
                    } else {
                        pen.faded(solid.get(), |pen| draw_side(pen, shown, card, &shared))
                    }
                });
                b
            })
            .collect();
        Self { shown, heading, buttons, arranged: None }
    }

    /// `active`: in a game, with no page in front.
    pub fn update(&mut self, ctx: &Ctx, active: bool) {
        let mut slot = self.shown.borrow_mut();
        {
            let shared = ctx.shared.borrow();
            let hud = shared.hud.as_ref().filter(|h| !h.couch());
            let local = hud.and_then(|h| h.locals.first());
            let offer = local.and_then(|l| l.offer.as_ref());
            let full = hud.is_some_and(|h| h.picking_fullscreen());
            let you: PlayerId = local.map_or(0, |l| l.id);
            let same =
                |s: &Shown| offer.is_some_and(|o| o.offer.offer_id == s.offer.offer.offer_id);
            match &mut *slot {
                Some(s) if same(s) && s.leaving.is_none() => {
                    s.offer = offer.expect("it is the same one").clone();
                    s.full = full;
                }
                Some(s) => {
                    let age = s.leaving.unwrap_or(0.0) + dt();
                    s.leaving = Some(age);
                    if let Some(h) = hud {
                        s.destination = cards_spot(h, you);
                    }
                    if age > LEAVE_TIME || hud.is_none() {
                        *slot = None;
                    }
                }
                None => {
                    *slot = offer.map(|o| Shown {
                        offer: o.clone(),
                        full,
                        leaving: None,
                        destination: V2::ZERO,
                    });
                }
            }
        }
        let Some(shown) = &*slot else {
            self.arranged = None;
            self.heading.set_visible(false);
            self.buttons.iter_mut().for_each(|b| b.set_visible(false));
            return;
        };
        self.heading.set_visible(active || shown.full);
        let n = shown.offer.offer.cards.len().min(MAX_CARDS);
        let ready = shown.offer.age > GRACE && shown.offer.chosen.is_none();
        let arrange = self.arranged != Some((shown.offer.offer.offer_id, shown.full));
        self.arranged = Some((shown.offer.offer.offer_id, shown.full));
        let full = shown.full;
        // Changing nodes can emit signals that end up looking at this.
        drop(slot);

        for (i, b) in self.buttons.iter_mut().enumerate() {
            b.set_visible(i < n && (active || full));
            if i >= n {
                continue;
            }
            if arrange {
                let r = place_of(i, n, full);
                b.set_position(r.position);
                b.set_size(r.size);
                b.release_focus();
            }
            // In a fight keyboard and mouse belong to the blob: a shot at somebody behind the cards
            // must not choose one. There are keys for that.
            let usable = active && ready && full;
            b.set_focus_mode(if usable { FocusMode::ALL } else { FocusMode::NONE });
            b.set_mouse_filter(if usable { MouseFilter::STOP } else { MouseFilter::IGNORE });
        }
        // Nothing is selected at first, so that jumping does not pick a card.
        if full && ready && active && self.buttons.iter().take(n).all(|b| !b.has_focus()) {
            let input = Input::singleton();
            let pressed = |a: &str| input.is_action_just_pressed(a);
            if pressed("ui_left") {
                self.buttons[0].grab_focus();
            } else if pressed("ui_right") {
                self.buttons[n - 1].grab_focus();
            } else if pressed("ui_up") || pressed("ui_down") {
                self.buttons[n / 2].grab_focus();
            }
        }
    }

    /// Whether a choice made now is likely to be deliberate.
    pub fn ready(&self) -> bool {
        self.shown.borrow().as_ref().is_some_and(|s| s.offer.age > GRACE && s.leaving.is_none())
    }
}

struct Card {
    i: usize,
    hover: f32,
    tilt: f32,
    owned: usize,
    focus: bool,
}

/// How a card moves once the choice is made: `None` if it is not the chosen one and gone.
fn exit(shown: &Shown, i: usize) -> (bool, f32, f32) {
    let chosen = shown.offer.chosen.map(|(c, _)| c as usize);
    let since = shown.offer.chosen.map_or(0.0, |(_, age)| age as f32);
    let leaving = shown.leaving.unwrap_or(0.0);
    (
        chosen == Some(i),
        if chosen.is_some() { (since + leaving).max(0.001) } else { leaving },
        leaving,
    )
}

fn draw_full(pen: &mut Pen, shown: &Shown, card: Card, s: &Shared) {
    let Card { i, hover, tilt, owned, focus } = card;
    let id = shown.offer.offer.cards[i];
    let n = shown.offer.offer.cards.len();
    let age = shown.offer.age as f32 - i as f32 * 0.14;
    let mid = cards::CARD / 2.0;
    let place = place_of(i, n, true);
    let (mine, since, leaving) = exit(shown, i);

    // Arrive from below, face down, then turn over.
    let arrive = back_out(age / 0.4);
    let mut at = mid + v2(0.0, (1.0 - arrive) * 700.0);
    let fan = (i as f32 - (n - 1) as f32 / 2.0) * 0.022;
    let mut turn = fan * (1.0 - hover) + tilt;
    let mut scale = 1.0 + 0.045 * hover;
    let mut alpha = 1.0;
    at.y += -10.0 * hover + (time() * 1.6 + i as f32 * 1.3).sin() * 4.0;
    if mine {
        let pop = (clamp01(since / 0.3) * PI).sin();
        scale += 0.12 * pop;
        let t = smooth(leaving / LEAVE_TIME);
        let goal = shown.destination - place.position;
        at = at.lerp(goal, t);
        scale *= 1.0 - 0.93 * t;
        turn += t * 0.6;
    } else if since > 0.0 {
        let t = clamp01(since / 0.35);
        at.y += t * t * 260.0;
        alpha = 1.0 - t;
        turn += fan * 6.0 * t;
    }
    pen.faded(alpha, |pen| {
        pen.at(at, turn, v2(scale, scale), |pen| {
            if focus && shown.offer.chosen.is_none() {
                let r = Rect2::new(-mid, cards::CARD).grow(12.0 + (time() * 5.0).sin() * 2.0);
                pen.round_line(r, 44.0, 6.0, rgb(YELLOW));
            }
            cards::flipping(pen, id, (age - 0.32) / 0.45, hover, owned);
        });
        let slot = first_slot(s);
        // Gamepads go through the cards one by one.
        if shown.offer.chosen.is_none() && age > 0.8 && s.kind_of(slot) == Kind::Keyboard {
            key(pen, v2(mid.x, cards::CARD.y + 48.0), s, i, 21.0);
        }
    });
}

fn draw_side(pen: &mut Pen, shown: &Shown, card: Card, s: &Shared) {
    let Card { i, hover, owned, .. } = card;
    let id = shown.offer.offer.cards[i];
    let place = place_of(i, shown.offer.offer.cards.len(), false);
    let (mine, since, leaving) = exit(shown, i);
    let arrive = back_out((shown.offer.age as f32 - 0.1 - i as f32 * 0.08) / 0.35);
    let mut at = v2((1.0 - arrive) * 500.0 - 10.0 * hover, 0.0);
    let (mut alpha, mut scale) = (1.0, 1.0);
    if mine {
        let t = smooth(leaving / LEAVE_TIME);
        at = at.lerp(shown.destination - place.position, t);
        scale = (1.0 + 0.06 * (clamp01(since / 0.25) * PI).sin()) * (1.0 - 0.9 * t);
    } else if since > 0.0 {
        alpha = 1.0 - clamp01(since / 0.3);
        at.x += 300.0 * clamp01(since / 0.3);
    }
    pen.faded(alpha, |pen| {
        pen.at(at, 0.0, v2(scale, scale), |pen| {
            let r = Rect2::new(V2::ZERO, place.size);
            cards::row(pen, id, r, owned + 1, hover);
            if shown.offer.chosen.is_none() {
                key(pen, v2(4.0, 12.0), s, i, 19.0);
            }
        });
    });
}

fn first_slot(s: &Shared) -> usize {
    s.seats.first().map_or(0, |seat| seat.slot)
}

fn key(pen: &mut Pen, at: V2, s: &Shared, i: usize, size: f32) {
    if let Some(&deed) = Deed::PICKS.get(i) {
        key_cap(pen, at, s, s.kind_of(first_slot(s)), deed, size);
    }
}

fn heading_full(pen: &mut Pen, shown: &Shown) {
    let o = &shown.offer;
    let alpha = smooth(o.age as f32 / 0.3) * (1.0 - smooth(shown.leaving.unwrap_or(0.0) / 0.3));
    pen.faded(alpha, |pen| {
        let pop = back_out(o.age as f32 / 0.4);
        pen.at(v2(W / 2.0, 188.0), -0.012, v2(pop, pop), |pen| {
            let title = if o.offer.catch_up { "CATCH-UP PICK" } else { "PICK A CARD" };
            pen.text(title, V2::ZERO, display(78.0, rgb(CREAM)).outline(7.0));
        });
        let hint = match (o.offer.catch_up, o.offer.more) {
            (true, 0) => "to make up for the rounds you missed".to_string(),
            (true, n) => format!("to make up for the rounds you missed ({n} more after this)"),
            (false, 0) => "To even the odds. Yours until the match is over.".to_string(),
            (false, n) => format!("{n} more after this"),
        };
        pen.text(&hint, v2(W / 2.0, 250.0), body(27.0, rgb(LILAC)));
        timer(pen, &shown.offer, rect(W / 2.0 - 300.0, 280.0, 600.0, 22.0));
    });
}

fn heading_side(pen: &mut Pen, shown: &Shown, s: &Shared) {
    let o = &shown.offer;
    let arrive = back_out(o.age as f32 / 0.35);
    let leave =
        smooth((shown.leaving.unwrap_or(0.0) - 0.25) / 0.3) * (o.offer.more == 0) as u8 as f32;
    pen.at(v2((1.0 - arrive + leave) * 480.0, 0.0), 0.0, V2::ONE, |pen| {
        pen.boxed(SIDE, 28.0, Some(rgb(INK).with_alpha(0.8)), Some((4.0, rgb(ORANGE))), None);
        let (x, y) = (SIDE.position.x + 20.0, SIDE.position.y + 32.0);
        pen.text("CATCH-UP PICK", v2(x, y), display(29.0, rgb(CREAM)).left());
        if o.offer.more > 0 {
            let more = format!("{} more", o.offer.more);
            pen.text(&more, v2(SIDE.end().x - 20.0, y), body(22.0, rgb(YELLOW)).right());
        }
        let bottom = SIDE.end().y;
        timer(pen, &shown.offer, rect(x, bottom - 48.0, SIDE.size.x - 40.0, 14.0));
        let kind = s.kind_of(first_slot(s));
        let keys: Vec<String> =
            Deed::PICKS.iter().map(|&d| s.settings.controls.label(kind, d)).collect();
        let hint = if keys.iter().all(|k| k.starts_with("D-pad")) {
            "Use the d-pad - no need to stop fighting".to_string()
        } else {
            format!("Press {} - no need to stop fighting", keys.join(", "))
        };
        pen.text_fit(
            &hint,
            v2(SIDE.center().x, bottom - 18.0),
            SIDE.size.x - 30.0,
            body(18.0, rgb(LILAC)),
        );
    });
}
