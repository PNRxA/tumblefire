//! Explaining the game: a page with everything on it, the offer of a lesson for whoever is new,
//! and the prompts during that.

use super::blob::{Pose, blob};
use super::cards;
use super::controls;
use super::couch::{device_glyph, key_cap};
use super::icons::damage_glyph;
use super::kit::*;
use super::pages::{PageNode, page, window};
use super::rules::Purpose;
use super::{Action, Ctx, Page, Shared};
use crate::controls::{Deed, Kind, Source, pad};
use crate::couch::Device;
use crate::tutorial::{Coach, Step};
use godot::classes::Control;
use godot::prelude::*;
use std::f32::consts::TAU;
use tumblefire_core::cards::{CARDS, Rarity};
use tumblefire_core::protocol::{DamageKind, PlayerLook};

type Picture = fn(&mut Pen, &Shared, V2);

/// Rules, controls, and the way to the lesson.
pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(90.0, 100.0, 1740.0, 890.0);
    window(ctx, &root, frame, "HOW TO PLAY");

    let c = ctx.clone();
    let body_rect = rect(130.0, 176.0, 1660.0, 690.0);
    sketch(ctx, &root, body_rect, move |pen| {
        let s = c.shared.borrow();
        let steps: [(&str, &str, Picture); 3] = [
            (
                "1. FIGHT",
                "Knock the others out, or push them out of the arena. The last one bouncing wins the round.",
                |pen, s, at| {
                    let me = s.mirror();
                    let foe = PlayerLook { color: me.color + 3, face: 3, ..Default::default() };
                    let kick = (time() * 1.6).fract();
                    let back = 10.0 * (1.0 - smooth(kick * 4.0));
                    let pose = Pose { gun: Some(0.0), look: v2(1.0, 0.0), ..Default::default() };
                    blob(pen, at + v2(-100.0 - back, 6.0), 40.0, me, pose);
                    let x = -40.0 + 120.0 * (kick * 2.2).min(1.0);
                    if kick < 0.45 {
                        pen.circle(at + v2(x, 6.0), 11.0, rgb(INK));
                        pen.circle(at + v2(x, 6.0), 8.0, rgb(YELLOW));
                    }
                    let hit = smooth((kick - 0.45) * 6.0) * (1.0 - smooth((kick - 0.6) * 4.0));
                    let pose = Pose {
                        dead: hit > 0.3,
                        tilt: hit * 0.4,
                        look: v2(-1.0, 0.0),
                        ..Default::default()
                    };
                    blob(pen, at + v2(110.0 + hit * 14.0, 6.0 - hit * 14.0), 40.0, foe, pose);
                },
            ),
            (
                "2. PICK A CARD",
                "Whoever lost chooses one of three cards. They add up, and every one of them changes something.",
                |pen, _, at| {
                    for (i, any) in CARDS.iter().enumerate().take(3) {
                        let k = i as f32 - 1.0;
                        let lift = ((time() * 1.2 - i as f32 * 0.8).rem_euclid(3.2) - 0.4).abs();
                        let up = 14.0 * (1.0 - smooth(lift * 2.0));
                        let rare = CARDS.iter().filter(|c| c.rarity == Rarity::Rare);
                        let card = rare.clone().nth(i * 3).or(rare.clone().next()).unwrap_or(any);
                        pen.at(at + v2(k * 82.0, 4.0 - up), k * 0.09, v2(0.27, 0.27), |pen| {
                            cards::front(pen, card.id, 0.0, 0);
                        });
                    }
                },
            ),
            (
                "3. DO IT AGAIN",
                "Stronger every time, until somebody has won enough rounds. That is the match.",
                |pen, s, at| {
                    for i in 0..5 {
                        let p = at + v2(-120.0 + i as f32 * 60.0, 62.0);
                        let on = (time() * 0.9) as usize % 7 > i;
                        pen.tick(p, 14.0, on, false);
                    }
                    let pose = Pose { cheer: Some(time()), ..Default::default() };
                    blob(pen, at + v2(0.0, -2.0), 40.0, s.mirror(), pose);
                },
            ),
        ];
        let w = 300.0;
        for (i, (title, text, picture)) in steps.into_iter().enumerate() {
            let r = rect(i as f32 * (w + 14.0), 0.0, w, 382.0);
            // Three bills in a row, none of them quite straight.
            let x = r.center().x;
            let color = rgb([RED, ORANGE, GREEN][i]);
            pen.at(r.center(), [-0.010, 0.008, -0.006][i], V2::ONE, |pen| {
                pen.poster(r.size - v2(8.0, 10.0), color);
                let photo = rect(-w / 2.0 + 18.0, -174.0, w - 36.0, 172.0);
                pen.portrait_plate(photo, mix(color, rgb(QUIET), 0.45));
                pen.photo(photo, false, false);
            });
            picture(pen, &s, v2(x, 104.0));
            pen.text_fit(title, v2(x, 226.0), w - 52.0, stencil(39.0, rgb(INK)));
            pen.paragraph(text, v2(x, 308.0), w - 40.0, body(24.0, rgb(INK)));
        }
        // Good to know
        let tips = rect(0.0, 398.0, 928.0, 292.0);
        pen.well(tips);
        pen.strip("GOOD TO KNOW", tips.position + v2(14.0, 34.0), 25.0, rgb(PAPER));
        let (edge, _) = damage_glyph(DamageKind::RingOut);
        let lines = [
            ("boot", "Shots push you back. Shoot down to fly, or to stay in the air."),
            ("jump", "Jump again on any wall. Hold down to fall faster and through ledges."),
            ("pulse", "The pulse turns bullets around. Wait for the right moment."),
            (edge, "Falling out is the end, however healthy you are. Off the side, hurry back."),
            ("clock", "If a round takes too long, the arena closes in."),
            ("cards", "Losing makes you stronger. Do not give up."),
        ];
        for (i, (icon, text)) in lines.into_iter().enumerate() {
            let y = tips.position.y + 76.0 + i as f32 * 36.0;
            pen.stamp(icon, v2(38.0, y), 14.0, rgb(INK), rgb(YELLOW));
            pen.text_fit(text, v2(66.0, y), 840.0, body(25.0, rgb(PAPER)).left());
        }

        // Controls, as they are now
        let x = 948.0;
        let r = rect(x, 0.0, 712.0, 690.0);
        pen.slip(r);
        pen.strip("CONTROLS", v2(x + 14.0, 34.0), 25.0, rgb(YELLOW));
        device_glyph(pen, v2(x + 290.0, 34.0), 14.0, Device::Keyboard, rgb(INK));
        device_glyph(pen, v2(x + 510.0, 34.0), 14.0, Device::Pad(0), rgb(INK));
        let rows = controls::overview(&s.settings.controls);
        let step = (600.0 / rows.len() as f32).min(62.0);
        for (i, (what, keys, pad)) in rows.iter().enumerate() {
            let y = 64.0 + step * i as f32;
            pen.fill(rect(x + 18.0, y, 676.0, 2.0), rgb(INK).with_alpha(0.22));
            let y = y + step / 2.0;
            let bright = body(26.0, rgb(INK)).left();
            pen.text(what, v2(x + 30.0, y), body(25.0, rgb(INK).with_alpha(0.8)).left());
            pen.text_fit(keys, v2(x + 272.0, y), 204.0, bright);
            pen.text_fit(pad, v2(x + 492.0, y), 200.0, bright);
        }
        let text = "They can be changed in the settings.";
        pen.text(text, v2(r.center().x, 670.0), body(21.0, rgb(INK)));
    });

    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let y = 884.0;
    let first = button(
        ctx,
        &root,
        rect(130.0, y, 560.0, 78.0),
        "SHOW ME: PLAY THE LESSON",
        ORANGE,
        act(Action::Tutorial),
    );
    button(ctx, &root, rect(714.0, y, 380.0, 78.0), "PRACTICE RANGE", BLUE, act(Action::Practice));
    button(
        ctx,
        &root,
        rect(1118.0, y, 380.0, 78.0),
        "CODEX",
        VIOLET,
        act(Action::Open(Page::Codex)),
    );
    button(ctx, &root, rect(1522.0, y, 268.0, 78.0), "DONE", GO, act(Action::Back));
    PageNode::new(root, &first)
}

/// Offers the lesson to somebody who is here for the first time.
pub fn invite(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(510.0, 290.0, 900.0, 470.0);
    window(ctx, &root, frame, "NEW HERE?");
    let c = ctx.clone();
    sketch(ctx, &root, frame, move |pen| {
        let s = c.shared.borrow();
        let hop = (time() * 3.0).sin().abs();
        pen.at(v2(450.0, 178.0), -0.01, V2::ONE, |pen| pen.poster(v2(820.0, 264.0), rgb(ORANGE)));
        let pose = Pose {
            squash: 0.92 + 0.12 * hop,
            cheer: None,
            look: v2(0.8, 0.1),
            ..Default::default()
        };
        blob(pen, v2(170.0, 196.0 - hop * 22.0), 74.0, s.mirror(), pose);
        let style = stencil(38.0, rgb(INK)).left();
        pen.text("A lesson takes two minutes.", v2(290.0, 140.0), style);
        for (i, line) in [
            "Move, jump, shoot, push, pick a card.",
            "Every step can be skipped, and you find it",
            "again under How to play.",
        ]
        .into_iter()
        .enumerate()
        {
            pen.text(line, v2(290.0, 192.0 + i as f32 * 34.0), body(28.0, rgb(INK)).left());
        }
    });
    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let yes = button(
        ctx,
        &root,
        rect(870.0, 622.0, 480.0, 96.0),
        "SHOW ME",
        ORANGE,
        act(Action::Tutorial),
    );
    button(ctx, &root, rect(570.0, 622.0, 270.0, 96.0), "NOT NOW", GREY, act(Action::Back));
    PageNode::new(root, &yes)
}

/// The lesson is over.
pub fn graduated(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    let frame = rect(460.0, 240.0, 1000.0, 580.0);
    window(ctx, &root, frame, "LESSON OVER");
    let c = ctx.clone();
    sketch(ctx, &root, frame, move |pen| {
        let s = c.shared.borrow();
        pen.at(v2(500.0, 218.0), -0.01, V2::ONE, |pen| {
            pen.poster(v2(900.0, 352.0), rgb(YELLOW));
        });
        for i in 0..14 {
            let a = i as f32 / 14.0 * TAU + time() * 0.2;
            let at = v2(500.0, 170.0);
            let (l, r) = (V2::from_angle(a), V2::from_angle(a + TAU / 28.0));
            pen.poly(&[at, at + l * 112.0, at + r * 112.0], rgb(YELLOW));
        }
        let pose = Pose { cheer: Some(time()), ..Default::default() };
        blob(pen, v2(500.0, 170.0), 62.0, s.mirror(), pose);
        pen.text(Step::Done.title(), v2(500.0, 314.0), display(58.0, rgb(INK)));
        let text = "The rest is practice, luck and cards.";
        pen.text(text, v2(500.0, 370.0), body(28.0, rgb(INK)));
    });
    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let play = button(
        ctx,
        &root,
        rect(520.0, 654.0, 400.0, 96.0),
        "PLAY VS BOTS",
        ORANGE,
        act(Action::Setup(Purpose::Offline)),
    );
    button(ctx, &root, rect(944.0, 654.0, 216.0, 96.0), "STAY HERE", PLAIN, act(Action::Back));
    button(ctx, &root, rect(1184.0, 654.0, 216.0, 96.0), "MENU", GREY, act(Action::Leave));
    PageNode::new(root, &play)
}

// ---------------------------------------------------------------- during the lesson

/// Something to press that is not a button. Returns how wide it is.
fn word_cap(pen: &mut Pen, x: f32, y: f32, text: &str, size: f32) -> f32 {
    let style = stencil(size * 1.2, rgb(INK));
    let w = pen.width(text, style) + size * 1.1;
    pen.cap(rect(x, y - size, w, size * 2.0), text, style.size);
    w
}

/// The keys for a step on the device in use. Returns where they end.
fn keys(pen: &mut Pen, s: &Shared, kind: Kind, step: Step, mut x: f32, y: f32) -> f32 {
    let size = 17.0;
    let sticks = ["Left stick", "Right stick"];
    let (walk, aim) = if s.settings.controls.swap_sticks { (1, 0) } else { (0, 1) };
    if matches!(step, Step::Shoot | Step::Fight) {
        x += word_cap(pen, x, y, if kind == Kind::Pad { sticks[aim] } else { "Mouse" }, size) + 8.0;
        pen.text("+", v2(x + 5.0, y), display(24.0, rgb(QUIET)));
        x += 18.0;
    }
    if step == Step::Move && kind == Kind::Pad {
        return x + word_cap(pen, x, y, sticks[walk], size) + 14.0;
    }
    for deed in step.deeds() {
        // As wide as `key_cap` is going to be.
        let source = s.settings.controls.sources(kind, *deed).next();
        let label = source.map_or("?".into(), Source::label);
        let arrow = |s| matches!(s, Source::Button(pad::UP..=pad::RIGHT));
        let label = if source.is_some_and(arrow) { String::new() } else { label };
        let w = (pen.width(&label, stencil(size * 1.3, rgb(INK))) + size * 0.7).max(size * 2.0);
        key_cap(pen, v2(x + w / 2.0, y), s, kind, *deed, size);
        x += w + 8.0;
    }
    x + 6.0
}

/// What to do now, at the top of the screen.
pub fn coach(pen: &mut Pen, s: &Shared, coach: &Coach) {
    if coach.step == Step::Done {
        return;
    }
    let slot = s.seats.first().map_or(0, |x| x.slot);
    let kind = s.kind_of(slot);
    // Whoever is choosing wants to know about that.
    let step = if coach.cards { Step::Card } else { coach.step };
    let choosing = coach.cards;
    let w = 880.0;
    let slide = (1.0 - back_out(coach.age / 0.35)) * -60.0;
    let top = if choosing { 944.0 } else { 108.0 + slide };
    let r = rect(W / 2.0 - w / 2.0, top, w, 128.0);
    // Instructions, as they hang next to a machine.
    pen.note(r.grow(4.0), rgb(if coach.praise { GREEN } else { PAPER }));
    pen.round(r, 0.0, rgb(INK));
    pen.portrait_plate(rect(r.position.x + 10.0, r.position.y + 10.0, 112.0, 108.0), rgb(YELLOW));
    let p = r.position;
    let done = coach.praise && !choosing;
    let pose = Pose { cheer: done.then_some(coach.age), look: v2(0.8, 0.2), ..Default::default() };
    // The teacher
    let teacher = PlayerLook { color: 2, hat: 24, face: 8, ..Default::default() };
    blob(pen, p + v2(66.0, 76.0), 38.0, teacher, pose);
    if done {
        pen.text("VERY GOOD!", p + v2(138.0, 42.0), stencil(43.0, rgb(GOOD)).left());
    } else {
        let title = step.title().to_uppercase();
        pen.text_fit(&title, p + v2(138.0, 40.0), 380.0, stencil(39.0, rgb(PAPER)).left());
    }
    let x = keys(pen, s, kind, step, p.x + 136.0, p.y + 86.0);
    let room = r.end().x - x - 26.0;
    let text = body(25.0, rgb(PAPER)).left();
    let lines = pen.wrap(step.text(), room, text);
    for (i, line) in lines.iter().enumerate() {
        let y = p.y + 86.0 + (i as f32 - (lines.len() - 1) as f32 / 2.0) * 26.0;
        pen.text(line, v2(x, y), text);
    }
    // How far along the lesson is, and the way out of this step
    for (i, one) in Step::ALL.iter().enumerate() {
        let at = v2(r.end().x - 350.0 + i as f32 * 22.0, p.y + 34.0);
        let (color, size) = if coach.done.contains(one) {
            (GREEN, 7.0)
        } else if *one < coach.step {
            (GREY, 7.0)
        } else if *one == coach.step {
            (YELLOW, 8.0 + (time() * 4.0).sin())
        } else {
            (DIM, 6.0)
        };
        pen.fill(Rect2::new(at - v2(size, size), v2(size, size) * 2.0), rgb(color));
    }
    pen.text("skip", v2(r.end().x - 24.0, p.y + 34.0), body(22.0, rgb(PAPER_EDGE)).right());
    key_cap(pen, v2(r.end().x - 100.0, p.y + 33.0), s, kind, Deed::Scores, 13.0);
    if !choosing && coach.share > 0.0 {
        let bar = rect(p.x + 24.0, r.end().y - 8.0, w - 48.0, 7.0);
        pen.fill(bar, rgb(DIM));
        let color = rgb(if done { GREEN } else { YELLOW });
        pen.fill(rect(bar.position.x, bar.position.y, bar.size.x * coach.share, 7.0), color);
    }
}
