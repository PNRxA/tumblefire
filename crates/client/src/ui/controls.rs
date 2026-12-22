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
        for (i, deed) in Deed::ALL.iter().enumerate() {
            let y = TOP + i as f32 * ROW;
            if i % 2 == 0 {
                pen.round(rect(116.0, y, 1246.0, ROW), 12.0, rgb(NIGHT));
            }
            let style = body(21.0, rgb(CREAM)).left();
            pen.text(deed.title(), v2(134.0, y + ROW / 2.0), style);
        }
        let head = display(25.0, rgb(YELLOW)).left();
        let y = TOP - 28.0;
        device_glyph(pen, v2(412.0, y), 14.0, Device::Keyboard, rgb(YELLOW));
        pen.text("KEYBOARD AND MOUSE", v2(442.0, y), head);
        device_glyph(pen, v2(1002.0, y), 14.0, Device::Pad(0), rgb(YELLOW));
        pen.text("GAMEPADS", v2(1032.0, y), head);
        let hint =
            "Pick a box, then press what you want there.   Esc: never mind   Delete: empty it";
        pen.text(
            hint,
            v2(134.0, TOP + Deed::ALL.len() as f32 * ROW + 26.0),
            body(20.0, rgb(LILAC)).left(),
        );
        let more = "Menus, joining (A) and dropping out (hold View) always work the same.";
        pen.text(
            more,
            v2(134.0, TOP + Deed::ALL.len() as f32 * ROW + 52.0),
            body(20.0, rgb(LILAC)).left(),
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
                let mut hover = 0.0;
                drawn(ctx, &b, move |pen| {
                    let s = c.shared.borrow();
                    let hot = me.is_hovered() || focused(&me);
                    ease_to(&mut hover, hot as u8 as f32, 18.0);
                    let r = Rect2::new(V2::ZERO, CELL);
                    let waiting =
                        s.capture.is_some_and(|c| (c.kind, c.deed, c.place) == (kind, deed, place));
                    if waiting {
                        let blink = 0.5 + 0.5 * (time() * 8.0).sin();
                        pen.round(r, 11.0, mix(rgb(ORANGE), rgb(YELLOW), blink));
                        pen.text("press...", r.center(), display(19.0, rgb(INK)));
                        return;
                    }
                    let source = s.settings.controls.get(kind, deed)[place];
                    let base = if source.is_some() { 0x43396a } else { 0x241d38 };
                    pen.round(r, 11.0, mix(rgb(base), rgb(0x6a5aa8), hover));
                    if focused(&me) {
                        pen.round_line(r.grow(4.0), 14.0, 4.0, rgb(YELLOW));
                    }
                    match source {
                        Some(x) => {
                            let style = display(20.0, rgb(CREAM));
                            pen.text_fit(&x.label(), r.center(), CELL.x - 16.0, style);
                        }
                        None if hot => {
                            glyph(pen, "plus", r.center(), 9.0, rgb(CREAM), rgb(INK));
                        }
                        None => {}
                    }
                });
                first.get_or_insert(b);
            }
        }
    }

    // Sticks
    let (x, w) = (1396.0, 402.0);
    sketch(ctx, &root, rect(x, TOP - 28.0, 1.0, 1.0), |pen| {
        pen.text("STICKS", V2::ZERO, display(25.0, rgb(YELLOW)).left());
    });
    let (c, look) = (ctx.clone(), ctx.clone());
    let flip = move || {
        let controls = &mut c.shared.borrow_mut().settings.controls;
        controls.swap_sticks = !controls.swap_sticks;
        c.act(Action::SettingsChanged);
    };
    button_with(ctx, &root, rect(x, TOP + 6.0, w, 72.0), 0x6a5aa8, flip, move |pen, size| {
        let swapped = look.shared.borrow().settings.controls.swap_sticks;
        let text = if swapped { "Left aims, right moves" } else { "Left moves, right aims" };
        pen.text_fit(text, size / 2.0, size.x - 30.0, display(26.0, rgb(CREAM)));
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
            pen.text(name, V2::ZERO, body(24.0, rgb(CREAM)).left());
            pen.text(hint, v2(0.0, 26.0), body(17.0, rgb(GREY)).left());
            let v = *get(&mut c.shared.borrow().settings.controls.clone());
            pen.text(&format!("{:.0}%", v * 100.0), v2(w, 0.0), display(24.0, rgb(LILAC)).right());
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
    button(ctx, &root, done, "DONE", 0x3fa655, move || c.act(Action::Back));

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
        pen.fill(rect(0.0, 0.0, W, H), rgb(0x120d20).with_alpha(0.6));
        let r = rect(W / 2.0 - 420.0, 360.0, 840.0, 330.0);
        pen.panel(r, 34.0);
        let s = c.shared.borrow();
        let Some(capture) = s.capture else { return };
        let Some((source, other)) = capture.conflict else { return };
        let title = format!("{} is taken", source.label());
        pen.text_fit(&title, v2(W / 2.0, 426.0), 760.0, display(46.0, rgb(CREAM)));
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
        pen.paragraph(&text, v2(W / 2.0, 506.0), 740.0, body(27.0, rgb(LILAC)));
    });
    let c = ctx.clone();
    let yes = rect(W / 2.0 - 380.0, 576.0, 430.0, 84.0);
    let mut yes =
        button(ctx, &cover, yes, "SWAP", ORANGE, move || c.act(Action::AnswerRebind(true)));
    let c = ctx.clone();
    let no = rect(W / 2.0 + 80.0, 576.0, 300.0, 84.0);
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
