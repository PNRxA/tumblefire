//! The page for changing what each key and button does.

use super::couch::device_glyph;
use super::icons::glyph;
use super::kit::*;
use super::pages::{PageNode, page, window};
use super::{Action, Ctx};
use crate::controls::{Controls, Deed, Kind, Source, places};
use crate::couch::Device;
use godot::classes::Control;
use godot::classes::control::MouseFilter;
use godot::prelude::*;

/// Somebody clicked on a binding and is about to press what they want there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capture {
    pub kind: Kind,
    pub deed: Deed,
    pub place: usize,
    /// Seconds.
    pub age: f64,
    /// What was pressed, if something else has that already.
    pub conflict: Option<(Source, Deed)>,
}

const FRAME: Rect2 = rect(90.0, 96.0, 1740.0, 920.0);
const TOP: f32 = 212.0;
const ROW: f32 = 38.5;
const CELL: V2 = v2(178.0, 33.0);

fn cell(kind: Kind, row: usize, place: usize) -> Rect2 {
    let x = if kind == Kind::Keyboard { 396.0 } else { 986.0 };
    let at = v2(x + place as f32 * (CELL.x + 8.0), TOP + row as f32 * ROW + 2.75);
    Rect2::new(at, CELL)
}

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    window(ctx, &root, FRAME, "CONTROLS");
    sketch(ctx, &root, rect(0.0, 0.0, W, H), |pen| {
        pen.slip(rect(112.0, TOP - 6.0, 1254.0, Deed::ALL.len() as f32 * ROW + 14.0));
        for (i, deed) in Deed::ALL.iter().enumerate() {
            let y = TOP + i as f32 * ROW;
            if i > 0 {
                pen.fill(rect(126.0, y, 1226.0, 2.0), rgb(INK).with_alpha(0.2));
            }
            let style = body(23.0, rgb(INK)).left();
            pen.text(deed.title(), v2(134.0, y + ROW / 2.0), style);
        }
        let y = TOP - 30.0;
        for (x, device, text) in [
            (396.0, Device::Keyboard, "KEYBOARD AND MOUSE"),
            (986.0, Device::Pad(0), "GAMEPADS"),
        ] {
            let end = pen.strip(text, v2(x, y), 25.0, rgb(YELLOW));
            device_glyph(pen, v2(end + 30.0, y), 14.0, device, rgb(PAPER));
        }
        let hint =
            "Pick a box, then press what you want there.   Esc: never mind   Delete: empty it";
        pen.text(
            hint,
            v2(134.0, TOP + Deed::ALL.len() as f32 * ROW + 23.0),
            body(21.0, rgb(PAPER_EDGE)).left(),
        );
        let more = "Menus, joining (A) and dropping out (hold View) always work the same.";
        pen.text(
            more,
            v2(134.0, TOP + Deed::ALL.len() as f32 * ROW + 45.0),
            body(22.0, rgb(PAPER_EDGE)).left(),
        );
    });

    let mut first = None;
    for (row, deed) in Deed::ALL.into_iter().enumerate() {
        for kind in [Kind::Keyboard, Kind::Pad] {
            for place in 0..places(kind) {
                let c = ctx.clone();
                let r = cell(kind, row, place);
                let sounds = ("ui_hover", "ui_click");
                let b = bare_button(ctx, &root, r, sounds, move || {
                    c.act(Action::Rebind(kind, deed, place));
                });
                let (me, c) = (b.clone(), ctx.clone());
                drawn(ctx, &b, move |pen| {
                    let s = c.shared.borrow();
                    let hot = me.is_hovered() || focused(&me);
                    let r = Rect2::new(V2::ZERO, CELL);
                    let waiting =
                        s.capture.is_some_and(|c| (c.kind, c.deed, c.place) == (kind, deed, place));
                    if waiting {
                        // It is stamped on once something has been pressed.
                        let blink = (time() * 4.0) as u32 % 2 == 0;
                        pen.round(r.grow(5.0), 0.0, rgb(INK));
                        pen.round(r.grow(2.0), 0.0, rgb(if blink { YELLOW } else { ORANGE }));
                        pen.text("PRESS...", r.center(), stencil(22.0, rgb(INK)));
                        return;
                    }
                    let source = s.settings.controls.get(kind, deed)[place];
                    if focused(&me) {
                        pen.focus_ring(r);
                    }
                    let Some(source) = source else {
                        pen.empty_slot(r, hot);
                        if hot {
                            glyph(pen, "plus", r.center(), 9.0, rgb(INK), rgb(PAPER));
                        }
                        return;
                    };
                    let hold = Hold { hot, pressed: me.is_pressed(), ..Default::default() };
                    pen.slab_text(r, hold, &source.label().to_uppercase(), 21.0);
                });
                first.get_or_insert(b);
            }
        }
    }

    // Sticks
    let (x, w) = (1396.0, 402.0);
    sketch(ctx, &root, rect(x, TOP - 28.0, 1.0, 1.0), |pen| {
        pen.strip("STICKS", v2(0.0, -2.0), 25.0, rgb(YELLOW));
    });
    let (c, look) = (ctx.clone(), ctx.clone());
    let flip = move || {
        let controls = &mut c.shared.borrow_mut().settings.controls;
        controls.swap_sticks = !controls.swap_sticks;
        c.act(Action::SettingsChanged);
    };
    button_with(ctx, &root, rect(x, TOP + 6.0, w, 72.0), PLAIN, flip, move |pen, size| {
        let swapped = look.shared.borrow().settings.controls.swap_sticks;
        let text = if swapped { "LEFT AIMS, RIGHT MOVES" } else { "LEFT MOVES, RIGHT AIMS" };
        pen.text_fit(text, size / 2.0, size.x - 34.0, label_style(28.0));
    });
    type Get = fn(&mut Controls) -> &mut f32;
    // Name, what the ends of the slider mean, and which value it is.
    let sliders: [(&'static str, &'static str, (f32, f32), Get); 3] = [
        ("Dead zone, moving", "ignore a drifting stick", (0.05, 0.65), |c| &mut c.move_dead),
        ("Dead zone, aiming", "ignore a drifting stick", (0.05, 0.65), |c| &mut c.aim_dead),
        ("Aim speed", "lower is calmer", (0.1, 1.0), |c| &mut c.aim_speed),
    ];
    let mut nodes = vec![];
    for (i, (name, hint, (min, max), get)) in sliders.into_iter().enumerate() {
        let y = TOP + 118.0 + i as f32 * 104.0;
        let c = ctx.clone();
        sketch(ctx, &root, rect(x, y, 1.0, 1.0), move |pen| {
            pen.text(name, V2::ZERO, body(26.0, rgb(PAPER)).left());
            pen.text(hint, v2(0.0, 26.0), body(20.0, rgb(QUIET)).left());
            let v = *get(&mut c.shared.borrow().settings.controls.clone());
            pen.text(&format!("{:.0}%", v * 100.0), v2(w, 0.0), stencil(28.0, rgb(PAPER)).right());
        });
        let share = move |c: &Controls| (*get(&mut c.clone()) - min) / (max - min);
        let c = ctx.clone();
        let initial = share(&ctx.shared.borrow().settings.controls);
        let node = slider(ctx, &root, rect(x, y + 40.0, w, 44.0), initial, BLUE, move |v| {
            *get(&mut c.shared.borrow_mut().settings.controls) = min + v * (max - min);
            c.act(Action::SettingsChanged);
        });
        nodes.push((node, share));
    }

    for (text, kind, y) in
        [("RESET KEYBOARD", Kind::Keyboard, 656.0), ("RESET GAMEPADS", Kind::Pad, 736.0)]
    {
        let c = ctx.clone();
        button(ctx, &root, rect(x, y, w, 64.0), text, GREY, move || {
            c.act(Action::ResetControls(kind))
        });
    }
    let c = ctx.clone();
    let done = rect(x, 850.0, w, 84.0);
    button(ctx, &root, done, "DONE", GO, move || c.act(Action::Back));

    conflict(ctx, &root);
    let mut node = PageNode::new(root, first.as_ref().expect("there are deeds"));
    let c = ctx.clone();
    node.refresh = Box::new(move || {
        let controls = c.shared.borrow().settings.controls.clone();
        for (node, share) in &mut nodes {
            node.set_value_no_signal(share(&controls) as f64);
        }
    });
    node
}

/// Asks what to do about a key that is taken.
fn conflict(ctx: &Ctx, root: &Gd<Control>) {
    let mut cover = layer(root);
    cover.set_mouse_filter(MouseFilter::STOP);
    cover.set_visible(false);
    let c = ctx.clone();
    sketch(ctx, &cover, rect(0.0, 0.0, W, H), move |pen| {
        pen.shade(0.7);
        let r = rect(W / 2.0 - 430.0, 340.0, 860.0, 370.0);
        pen.at(r.center(), 0.0, V2::ONE, |pen| pen.poster(r.size, rgb(ORANGE)));
        let s = c.shared.borrow();
        let Some(capture) = s.capture else { return };
        let Some((source, other)) = capture.conflict else { return };
        let title = format!("{} is taken", source.label()).to_uppercase();
        pen.text_fit(&title, v2(W / 2.0, 426.0), 760.0, display(56.0, rgb(INK)));
        let before = s.settings.controls.get(capture.kind, capture.deed)[capture.place];
        let title = |d: Deed| d.title().to_lowercase();
        let text = match before {
            Some(b) => format!(
                "It is used to {}. Swap them, so that {} goes there instead?",
                as_verb(&title(other)),
                b.label()
            ),
            None => format!("It is used to {}. Take it away from there?", as_verb(&title(other))),
        };
        pen.paragraph(&text, v2(W / 2.0, 506.0), 740.0, body(29.0, rgb(INK)));
    });
    let c = ctx.clone();
    let yes = rect(W / 2.0 - 380.0, 590.0, 430.0, 84.0);
    let mut yes =
        button(ctx, &cover, yes, "SWAP", ORANGE, move || c.act(Action::AnswerRebind(true)));
    let c = ctx.clone();
    let no = rect(W / 2.0 + 80.0, 590.0, 300.0, 84.0);
    button(ctx, &cover, no, "KEEP", GREY, move || c.act(Action::AnswerRebind(false)));

    // Watches whether it is needed.
    let c = ctx.clone();
    let mut back: Option<Gd<Control>> = None;
    sketch(ctx, root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        let asking = c.shared.borrow().capture.is_some_and(|c| c.conflict.is_some());
        if asking && !cover.is_visible() {
            back = cover.get_viewport().and_then(|v| v.gui_get_focus_owner());
            cover.set_visible(true);
            yes.grab_focus();
        } else if !asking && cover.is_visible() {
            cover.set_visible(false);
            if let Some(mut b) = back.take() {
                b.grab_focus();
            }
        }
    });
}

/// "emote: laugh" is not something one does.
fn as_verb(title: &str) -> String {
    match title.strip_prefix("emote: ") {
        Some(which) => format!("show the {which} emote"),
        None => match title {
            "scoreboard" => "see the scoreboard".into(),
            "quick chat" => "open the quick chat".into(),
            _ => title.into(),
        },
    }
}

/// For the overview on the settings page: what each control does, on both devices.
pub fn overview(c: &Controls) -> Vec<(&'static str, String, String)> {
    let one = |deeds: &[Deed]| {
        let of = |kind| {
            let labels: Vec<String> = deeds.iter().map(|&d| c.label(kind, d)).collect();
            shorten(&labels)
        };
        (of(Kind::Keyboard), of(Kind::Pad))
    };
    let all = |deed: Deed| {
        let of = |kind| {
            let labels: Vec<String> = c.sources(kind, deed).take(2).map(|s| s.label()).collect();
            if labels.is_empty() { "-".into() } else { labels.join(" or ") }
        };
        (of(Kind::Keyboard), of(Kind::Pad))
    };
    let (roll, picks, emotes) =
        (one(&[Deed::Left, Deed::Right]), one(&Deed::PICKS), one(&Deed::EMOTES));
    let sticks = if c.swap_sticks { ("Right", "Left") } else { ("Left", "Right") };
    // The names of the sticks, rather than what they are for.
    let sided = |text: String| match text.as_str() {
        "Move left / Move right" => format!("{} stick", sticks.0),
        "Move down" => format!("{} stick down", sticks.0),
        _ => text,
    };
    let rows = [
        ("Roll", roll),
        ("Jump, wall jump", all(Deed::Jump)),
        ("Slam, drop through", all(Deed::Down)),
        ("Aim", ("Mouse".to_string(), format!("{} stick", sticks.1))),
        ("Fire", all(Deed::Fire)),
        ("Pulse", all(Deed::Pulse)),
        ("Reload", all(Deed::Reload)),
        ("Pick card", picks),
        ("Emotes", emotes),
        ("Quick chat", all(Deed::Chat)),
    ];
    rows.map(|(what, (keys, pad))| (what, keys, sided(pad))).to_vec()
}

/// `D-pad` rather than all of its directions.
fn shorten(labels: &[String]) -> String {
    if labels.iter().all(|l| l.starts_with("D-pad")) { "D-pad".into() } else { labels.join(" / ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overview_follows_the_bindings() {
        let mut c = Controls::default();
        let row = |c: &Controls, name| overview(c).into_iter().find(|r| r.0 == name).unwrap();
        assert_eq!(row(&c, "Roll"), ("Roll", "A / D".into(), "Left stick".into()));
        assert_eq!(row(&c, "Emotes").2, "D-pad");
        assert_eq!(row(&c, "Jump, wall jump").1, "W or Space");
        c.bind(Kind::Keyboard, Deed::Fire, 0, Some(Source::Key(70)));
        c.swap_sticks = true;
        assert_eq!(row(&c, "Fire").1, "F");
        assert_eq!(
            (row(&c, "Roll").2, row(&c, "Aim").2),
            ("Right stick".into(), "Left stick".into())
        );
    }

    #[test]
    fn the_table_fits() {
        let last = cell(Kind::Pad, Deed::ALL.len() - 1, places(Kind::Pad) - 1);
        assert!(FRAME.encloses(last) && last.end().x < 1380.0);
        assert!(cell(Kind::Keyboard, 0, 2).end().x < cell(Kind::Pad, 0, 0).position.x);
    }
}
