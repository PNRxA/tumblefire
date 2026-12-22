//! What somebody has achieved so far: numbers worth being proud of, what comes next, everything
//! there is to unlock, and the last matches.

use super::blob::{self, Pose, blob};
use super::cards;
use super::extra::Extra;
use super::grid::{Grid, Look, Spec};
use super::icons::glyph;
use super::kit::*;
use super::pages::{PageNode, page, pedestal, window};
use super::rules::{mode_icon, mode_name};
use super::tabs::tabs;
use super::wardrobe::{Stage, count, lock, progress_bar, sample};
use super::{Action, Ctx, Shared};
use crate::progress::goals::{GOALS, Goal, Item, Slot};
use crate::progress::{Match, Record, Totals, mode_key};
use godot::classes::Control;
use godot::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use tumblefire_core::maps;
use tumblefire_core::protocol::{Mode, Phase, PlayerLook};

const TITLES: [&str; 3] = ["OVERVIEW", "UNLOCKS", "MATCHES"];
const BODY: Rect2 = rect(110.0, 236.0, 1700.0, 740.0);

/// `1.2k` for things that get large.
pub fn short(n: u64) -> String {
    match n {
        0..10_000 => n.to_string(),
        10_000..1_000_000 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}
pub fn duration(seconds: f64) -> String {
    let minutes = (seconds / 60.0) as u64;
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {:02}", minutes / 60, minutes % 60)
    }
}

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    window(ctx, &root, rect(80.0, 96.0, 1760.0, 906.0), "PROFILE");
    let which: fn(&mut Extra) -> &mut usize = |e| &mut e.profile;
    let bar = tabs(ctx, &root, rect(110.0, 160.0, 1160.0, 56.0), &TITLES, which);
    // With several people: whose it is, and on to the next one.
    let c = ctx.clone();
    let next = move || {
        let s = c.shared.borrow();
        let slots: Vec<_> = s.seats.iter().map(|x| x.slot).collect();
        let at = slots.iter().position(|x| *x == s.selected).map_or(0, |i| i + 1);
        if let Some(&slot) = slots.get(at % slots.len().max(1)) {
            c.act(Action::Seat(slot));
        }
    };
    let c = ctx.clone();
    button_with(ctx, &root, rect(1296.0, 158.0, 244.0, 58.0), PANEL_HI, next, move |pen, size| {
        let s = c.shared.borrow();
        let p = &s.settings.profiles[s.selected];
        blob(pen, v2(36.0, size.y / 2.0 + 2.0), 18.0, p.look, Pose::default());
        let style = display(23.0, rgb(CREAM)).left();
        pen.text_fit(&p.name, v2(64.0, size.y / 2.0), size.x - 78.0, style);
    });
    let c = ctx.clone();
    button(ctx, &root, rect(1560.0, 158.0, 250.0, 58.0), "DONE", 0x3fa655, move || {
        c.act(Action::Back)
    });

    let overview = layer(&root);
    let c = ctx.clone();
    sketch(ctx, &overview, BODY, move |pen| overview_tab(pen, &c.shared.borrow()));
    let unlocks = layer(&root);
    let goals = goals_tab(ctx, &unlocks);
    let matches = layer(&root);
    let list = matches_tab(ctx, &matches);
    let layers = [(overview, None), (unlocks, Some(goals)), (matches, Some(list))];
    let c = ctx.clone();
    let mut shown = usize::MAX;
    sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        let tab = c.shared.borrow().extra.profile.min(TITLES.len() - 1);
        if tab != shown {
            shown = tab;
            for (i, (layer, grid)) in layers.iter().enumerate() {
                layer.clone().set_visible(i == tab);
                if let Some(grid) = grid.as_ref().filter(|_| i == tab) {
                    grid.rewind();
                }
            }
        }
    });
    PageNode::new(root, &bar.buttons[0])
}

// ---------------------------------------------------------------- overview

fn tile(pen: &mut Pen, r: Rect2, label: &str, value: &str, color: u32) {
    pen.round(r, 24.0, rgb(NIGHT));
    pen.round(rect(r.position.x + 20.0, r.end().y - 14.0, 44.0, 5.0), 2.5, rgb(color));
    let at = r.position + v2(20.0, 46.0);
    pen.text_fit(value, at, r.size.x - 36.0, display(46.0, rgb(color)).left());
    pen.text_fit(
        label,
        r.position + v2(20.0, 84.0),
        r.size.x - 34.0,
        body(20.0, rgb(LILAC)).left(),
    );
}

/// A share as part of a circle.
fn dial(pen: &mut Pen, at: V2, r: f32, share: f32, color: Color, label: &str) {
    pen.ring(at, r, 14.0, rgb(INK));
    let share = clamp01(share);
    if share > 0.005 {
        pen.arc(at, r, -PI / 2.0, -PI / 2.0 + TAU * share, 14.0, color);
    }
    pen.text(&format!("{:.0}%", share * 100.0), at, display(r * 0.52, rgb(CREAM)));
    pen.text(label, at + v2(0.0, r + 28.0), body(20.0, rgb(LILAC)));
}

fn heading(pen: &mut Pen, at: V2, text: &str) {
    pen.text(text, at, display(23.0, rgb(YELLOW)).left());
}

fn overview_tab(pen: &mut Pen, s: &Shared) {
    let r = s.record();
    let t = &r.ranked;
    let ratio = |a: u32, b: u32| if b == 0 { 0.0 } else { a as f32 / b as f32 };

    // The person themself
    let me = rect(0.0, 0.0, 330.0, 420.0);
    pen.round(me, 30.0, rgb(NIGHT));
    pedestal(pen, v2(165.0, 268.0), 82.0, s.settings.profiles[s.selected].look);
    let name = &s.settings.profiles[s.selected].name;
    pen.text_fit(name, v2(165.0, 350.0), 290.0, display(34.0, rgb(CREAM)));
    let have = r.unlocked.len();
    let all: usize = GOALS.iter().map(|g| g.gives.len()).sum();
    pen.text(&format!("{have} of {all} things unlocked"), v2(165.0, 388.0), body(20.0, rgb(LILAC)));

    // Headlines
    let tiles = [
        ("matches won", format!("{}", t.wins), YELLOW),
        ("rounds won", format!("{}", t.round_wins), ORANGE),
        ("knock-outs", short(t.kills as u64), RED),
        ("damage dealt", short(t.damage), BLUE),
        ("best streak", r.best.streak.to_string(), GREEN),
        ("time in the arena", duration(t.seconds), LILAC),
        ("best knock-out round", r.best.kills.to_string(), RED),
        (
            "fastest round",
            if r.best.fastest > 0.0 { format!("{:.1} s", r.best.fastest) } else { "-".into() },
            BLUE,
        ),
    ];
    let (w, h, gap) = (208.0, 112.0, 14.0);
    for (i, (label, value, color)) in tiles.into_iter().enumerate() {
        let at = v2(350.0 + (i % 4) as f32 * (w + gap), (i / 4) as f32 * (h + gap));
        tile(pen, Rect2::new(at, v2(w, h)), label, &value, color);
    }
    // Shares
    let box_ = rect(350.0, 252.0, 874.0, 168.0);
    pen.round(box_, 26.0, rgb(NIGHT));
    let dials = [
        ("matches won", ratio(t.wins, t.matches), YELLOW),
        ("rounds won", ratio(t.round_wins, t.rounds), ORANGE),
        ("shots that hit", t.accuracy(), BLUE),
        ("own goals", ratio(t.blunders, t.deaths), GREY),
    ];
    for (i, (label, share, color)) in dials.into_iter().enumerate() {
        let at = v2(350.0 + 109.0 + i as f32 * 218.5, 252.0 + 68.0);
        dial(pen, at, 47.0, share, rgb(color), label);
    }

    // Favourite card
    let fav = rect(1244.0, 0.0, 456.0, 420.0);
    pen.round(fav, 30.0, rgb(NIGHT));
    heading(pen, fav.position + v2(24.0, 30.0), "FAVOURITE CARD");
    match r.favourite() {
        Some((id, stat)) => {
            pen.at(fav.position + v2(142.0, 232.0), -0.03, v2(0.62, 0.62), |pen| {
                cards::front(pen, id, 0.0, 0);
            });
            let x = fav.position.x + 282.0;
            for (i, (n, label)) in [
                (stat.picked, "times picked"),
                (stat.won, "rounds won"),
                (stat.seen, "times offered"),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 118.0 + i as f32 * 92.0;
                pen.text(&n.to_string(), v2(x, y), display(42.0, rgb(CREAM)).left());
                pen.text(label, v2(x, y + 34.0), body(20.0, rgb(LILAC)).left());
            }
        }
        None => {
            pen.at(fav.center() + v2(0.0, 20.0), -0.03, v2(0.5, 0.5), cards::back);
        }
    }

    // How it has been going: the last matches, oldest first.
    let form = rect(0.0, 440.0, 560.0, 300.0);
    pen.round(form, 30.0, rgb(NIGHT));
    heading(pen, form.position + v2(24.0, 30.0), "FORM");
    let recent: Vec<&Match> = r.recent.iter().take(14).collect();
    if recent.is_empty() {
        let text = "Play a match, and it shows up here.";
        pen.text(text, form.center(), body(23.0, rgb(LILAC)));
    }
    let base = form.end().y - 44.0;
    pen.round(rect(24.0, base, 512.0, 4.0), 2.0, rgb(PANEL_HI));
    for (i, m) in recent.iter().rev().enumerate() {
        let x = 24.0 + 512.0 * (i as f32 + 0.5) / recent.len().max(8) as f32;
        let share = 1.0 - (m.place.max(1) - 1) as f32 / m.players.max(2) as f32;
        let h = 150.0 * share;
        let won = m.place == 1;
        let color =
            rgb(if won { YELLOW } else { 0x7e6bc4 }).with_alpha(if m.easy { 0.55 } else { 1.0 });
        pen.round(rect(x - 13.0, base - h, 26.0, h), 9.0, color);
        if won {
            glyph(pen, "crown", v2(x, base - h - 16.0), 10.0, rgb(YELLOW), rgb(NIGHT));
        }
        pen.text(&m.place.to_string(), v2(x, base + 20.0), display(17.0, rgb(LILAC)));
    }

    // Modes
    let modes = rect(580.0, 440.0, 540.0, 300.0);
    pen.round(modes, 30.0, rgb(NIGHT));
    heading(pen, modes.position + v2(24.0, 30.0), "MATCHES WON BY MODE");
    let step = 232.0 / Mode::ALL.len() as f32;
    for (i, mode) in Mode::ALL.into_iter().enumerate() {
        let y = modes.position.y + 58.0 + step * (i as f32 + 0.5);
        let tally = r.modes.get(&mode_key(mode)).copied().unwrap_or_default();
        glyph(pen, mode_icon(mode), v2(616.0, y), 13.0, rgb(ORANGE), rgb(NIGHT));
        pen.text_fit(mode_name(mode), v2(640.0, y), 200.0, body(21.0, rgb(CREAM)).left());
        let bar = rect(850.0, y - 9.0, 180.0, 18.0);
        progress_bar(pen, bar, ratio(tally.won, tally.played), rgb(ORANGE));
        let text = format!("{}/{}", tally.won, tally.played);
        pen.text(&text, v2(1100.0, y), display(19.0, rgb(LILAC)).right());
    }

    // What next
    let next = rect(1140.0, 440.0, 560.0, 300.0);
    pen.round(next, 30.0, rgb(NIGHT));
    heading(pen, next.position + v2(24.0, 30.0), "WHAT'S NEXT");
    for (i, goal) in r.next_goals().into_iter().take(4).enumerate() {
        let y = next.position.y + 78.0 + i as f32 * 60.0;
        let x = next.position.x + 24.0;
        pen.text_fit(goal.text, v2(x, y), 370.0, body(21.0, rgb(CREAM)).left());
        pen.text(&count(goal, r), v2(next.end().x - 24.0, y), body(18.0, rgb(LILAC)).right());
        progress_bar(pen, rect(x, y + 18.0, 512.0, 11.0), goal.share(r), rgb(YELLOW));
    }
}

// ---------------------------------------------------------------- unlocks

/// What a goal gives, in a row starting at `x`.
fn prizes(pen: &mut Pen, goal: &Goal, at: V2, r: f32, look: PlayerLook, stages: &mut Stages) {
    for (i, &item) in goal.gives.iter().enumerate() {
        let c = at + v2(i as f32 * r * 2.5, 0.0);
        pen.circle(c, r * 1.12, rgb(INK).with_alpha(0.5));
        let stage = stages.entry(item).or_default();
        pen.at(c, 0.0, V2::ONE, |pen| {
            let r = if item.0 == Slot::Trail { r * 0.72 } else { r * 0.8 };
            sample(pen, item, look, r, stage, false);
        });
    }
}
pub type Stages = BTreeMap<Item, Stage>;

fn goals_tab(ctx: &Ctx, root: &Gd<Control>) -> Grid {
    let stages: RefCell<Stages> = RefCell::default();
    let c = ctx.clone();
    // Those that come next are first, those that are done are last.
    let order = |r: &Record| -> Vec<&'static Goal> {
        let mut goals = r.next_goals();
        let left: Vec<_> = goals.iter().map(|g| g.title).collect();
        goals.extend(GOALS.iter().filter(|g| !left.contains(&g.title)));
        goals
    };
    let mut sorted: (usize, usize, Vec<&'static Goal>) = (usize::MAX, 0, vec![]);
    let cell = move |pen: &mut Pen, i: usize, size: V2, look: Look| {
        let s = c.shared.borrow();
        let r = s.record();
        if (sorted.0, sorted.1) != (s.selected, r.unlocked.len()) || i == 0 {
            sorted = (s.selected, r.unlocked.len(), order(r));
        }
        let Some(goal) = sorted.2.get(i) else { return };
        let done = goal.gives.iter().all(|i| r.unlocked.contains(i));
        let hot = look.hot || (look.selected && nav());
        let bg = if hot { rgb(PANEL_HI) } else { rgb(NIGHT) };
        let edge = rgb(if done { 0x4f9a5c } else { 0x3a3058 });
        pen.boxed(Rect2::new(V2::ZERO, size), 24.0, Some(bg), Some((3.0, edge)), None);
        let ink = rgb(if done { GREEN } else { YELLOW });
        pen.text_fit(goal.title, v2(24.0, 32.0), size.x - 200.0, display(26.0, ink).left());
        pen.text_fit(goal.text, v2(24.0, 66.0), size.x - 48.0, body(20.0, rgb(CREAM)).left());
        let look = s.settings.profiles[s.selected].look;
        prizes(pen, goal, v2(46.0, 122.0), 28.0, look, &mut stages.borrow_mut());
        let names: Vec<_> = goal.gives.iter().map(|i| i.name()).collect();
        let x = 46.0 + goal.gives.len() as f32 * 70.0 - 24.0;
        let style = body(17.0, rgb(LILAC)).left();
        pen.text_fit(&names.join(", "), v2(x, 110.0), size.x - x - 20.0, style);
        if done {
            glyph(pen, "check", v2(size.x - 34.0, 32.0), 13.0, rgb(GREEN), bg);
        } else {
            lock(pen, v2(size.x - 32.0, 30.0), 11.0, rgb(LILAC));
            let text = count(goal, r);
            pen.text(&text, v2(size.x - 54.0, 32.0), body(17.0, rgb(LILAC)).right());
            progress_bar(pen, rect(x, 130.0, size.x - x - 24.0, 12.0), goal.share(r), rgb(YELLOW));
        }
    };
    let spec = Spec { columns: 3, height: 162.0, gap: 14.0 };
    let area = rect(BODY.position.x - 10.0, BODY.position.y - 10.0, 1734.0, 750.0);
    Grid::new(ctx, root, area, spec, || GOALS.len(), |_| {}, cell)
}

// ---------------------------------------------------------------- matches

fn ago(when: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let minutes = now.map_or(0, |n| n.as_secs()).saturating_sub(when) / 60;
    match minutes {
        0..2 => "just now".into(),
        2..60 => format!("{minutes} min ago"),
        60..120 => "an hour ago".into(),
        120..1440 => format!("{} hours ago", minutes / 60),
        1440..2880 => "yesterday".into(),
        _ => format!("{} days ago", minutes / 1440),
    }
}

fn matches_tab(ctx: &Ctx, root: &Gd<Control>) -> Grid {
    let map_names: BTreeMap<String, String> =
        maps::all().into_iter().map(|m| (maps::slug(&m.name), m.name)).collect();
    let c = ctx.clone();
    let count = move || c.shared.borrow().record().recent.len();
    let c = ctx.clone();
    let cell = move |pen: &mut Pen, i: usize, size: V2, look: Look| {
        let s = c.shared.borrow();
        let Some(m) = s.record().recent.get(i) else { return };
        let won = m.place == 1;
        let hot = look.hot || (look.selected && nav());
        let bg = rgb(if hot { PANEL_HI } else { NIGHT });
        pen.round(Rect2::new(V2::ZERO, size), 22.0, bg);
        let y = size.y / 2.0;
        let medal = rgb(match m.place {
            1 => 0xffc83d,
            2 => 0xc9d2ea,
            3 => 0xe0925a,
            _ => 0x5a4f80,
        });
        pen.circle(v2(52.0, y + 3.0), 29.0, medal.darkened(0.45));
        pen.circle(v2(52.0, y), 29.0, medal);
        pen.text(&m.place.to_string(), v2(52.0, y), display(32.0, rgb(INK)));
        let mode = Mode::ALL.into_iter().find(|&x| mode_key(x) == m.mode);
        let title =
            if won { "Won".to_string() } else { format!("Place {} of {}", m.place, m.players) };
        let style = display(26.0, rgb(if won { YELLOW } else { CREAM })).left();
        pen.text(&title, v2(104.0, y - 15.0), style);
        let style = body(19.0, rgb(LILAC)).left();
        pen.text(&ago(m.when), v2(104.0, y + 17.0), style);
        if let Some(mode) = mode {
            glyph(pen, mode_icon(mode), v2(376.0, y), 15.0, rgb(ORANGE), bg);
            pen.text_fit(
                mode_name(mode),
                v2(404.0, y - 15.0),
                250.0,
                body(23.0, rgb(CREAM)).left(),
            );
        }
        let map = map_names.get(&m.map).unwrap_or(&m.map);
        pen.text_fit(map, v2(404.0, y + 17.0), 250.0, style);
        glyph(pen, "skull", v2(700.0, y), 15.0, rgb(RED), bg);
        pen.text(&m.kills.to_string(), v2(728.0, y), display(26.0, rgb(CREAM)).left());
        if m.easy {
            let r = rect(782.0, y - 16.0, 150.0, 32.0);
            pen.round(r, 16.0, rgb(PANEL));
            pen.text("beginners only", r.center(), body(16.0, rgb(LILAC)));
        }
        let owned = super::state::stacks(&m.cards);
        let room = 13;
        for (k, &(id, n)) in owned.iter().take(room).enumerate() {
            cards::chip(pen, id, v2(985.0 + k as f32 * 50.0, y), 42.0, n);
        }
        if owned.len() > room {
            let at = v2(985.0 + room as f32 * 50.0, y);
            pen.text(&format!("+{}", owned.len() - room), at, display(20.0, rgb(LILAC)));
        }
    };
    let c = ctx.clone();
    sketch(ctx, root, BODY, move |pen| {
        if c.shared.borrow().record().recent.is_empty() {
            let mid = BODY.size / 2.0;
            blob(
                pen,
                mid - v2(0.0, 90.0),
                70.0,
                c.shared.borrow().mirror(),
                Pose { look: v2(0.0, 0.4), ..Default::default() },
            );
            pen.text("No matches yet", mid + v2(0.0, 30.0), display(40.0, rgb(LILAC)));
            let hint = "Finish one, and it will be remembered here.";
            pen.text(hint, mid + v2(0.0, 76.0), body(25.0, rgb(GREY)));
        }
    });
    let spec = Spec { columns: 1, height: 94.0, gap: 12.0 };
    let area = rect(BODY.position.x - 10.0, BODY.position.y - 10.0, 1734.0, 750.0);
    Grid::new(ctx, root, area, spec, count, |_| {}, cell)
}

// ---------------------------------------------------------------- after a match

/// Next to the standings: how it went for whoever plays here.
pub fn summaries(pen: &mut Pen, s: &Shared, area: Rect2, age: f32) {
    let list = &s.extra.summaries;
    if list.is_empty() {
        return;
    }
    let gap = 14.0;
    let w = (area.size.x - gap * (list.len() - 1) as f32) / list.len() as f32;
    for (i, (seat, m)) in list.iter().enumerate() {
        let come = smooth((age - 1.1 - i as f32 * 0.12) / 0.35);
        let x = area.position.x + i as f32 * (w + gap);
        let r = rect(x, area.position.y + 40.0 * (1.0 - come), w, area.size.y);
        pen.faded(come, |pen| {
            pen.panel(r, 26.0);
            let look = s.settings.profiles[*seat].look;
            let p = r.position;
            let title = if list.len() > 1 {
                s.settings.profiles[*seat].name.as_str()
            } else {
                "YOUR MATCH"
            };
            let color = if list.len() > 1 { blob::player_color(look) } else { rgb(YELLOW) };
            let place = format!("{} of {}", m.entry.place, m.entry.players);
            let style = display(25.0, rgb(if m.entry.place == 1 { YELLOW } else { CREAM }));
            let room = w - 64.0 - pen.width(&place, style);
            pen.text(&place, p + v2(w - 24.0, 32.0), style.right());
            pen.text_fit(title, p + v2(24.0, 32.0), room, display(25.0, color).left());
            let Totals { damage, rounds, round_wins, .. } = m.sums;
            let accuracy = format!("{:.0}%", m.sums.accuracy() * 100.0);
            let facts = [
                ("rounds won", format!("{round_wins}/{rounds}")),
                ("shots hit", accuracy),
                ("damage", short(damage)),
                ("knocked out", m.sums.kills.to_string()),
            ];
            let shown = if list.len() > 2 { 2 } else { 4 };
            let step = (w - 40.0) / if list.len() > 1 { 2.0 } else { 4.0 };
            for (k, (label, value)) in facts.iter().take(shown).enumerate() {
                let (col, row) = if list.len() > 1 { (k % 2, k / 2) } else { (k, 0) };
                let at = p + v2(20.0 + step * (col as f32 + 0.5), 74.0 + row as f32 * 62.0);
                pen.text(value, at, display(32.0, rgb(CREAM)));
                pen.text_fit(label, at + v2(0.0, 28.0), step - 6.0, body(17.0, rgb(LILAC)));
            }
            // The best news, one after the other.
            let mut news: Vec<(String, u32)> = vec![];
            news.extend(m.goals.iter().map(|g| (format!("Unlocked: {}", g.title), YELLOW)));
            news.extend(m.bests.iter().map(|b| (format!("New record: {b}"), GREEN)));
            if news.is_empty() {
                let next = s.extra.book.seats[*seat].next_goals();
                if let Some(goal) = next.first() {
                    let text = format!(
                        "Next: {} ({})",
                        goal.text,
                        count(goal, &s.extra.book.seats[*seat])
                    );
                    news.push((text, LILAC));
                }
            }
            if !m.ranked {
                news.push(("Against beginners only: counted separately".into(), LILAC));
            }
            let (text, color) = &news[(age / 2.6) as usize % news.len()];
            let line = rect(p.x + 14.0, r.end().y - 46.0, w - 28.0, 34.0);
            pen.round(line, 14.0, rgb(NIGHT));
            pen.text_fit(text, line.center(), w - 50.0, body(20.0, rgb(*color)));
        });
    }
}

/// Something has been unlocked: a banner in the corner, over whatever is going on.
pub fn celebrate(pen: &mut Pen, s: &Shared, stages: &mut Stages) {
    let Some((seat, goal, age)) = s.extra.unlocks.front() else { return };
    let come = back_out(age / 0.4).min(smooth((PARTY - age) / 0.3)).max(0.0);
    let look = s.settings.profiles[*seat].look;
    let w = 620.0;
    // Below the podium, next to the table of results.
    let over = s.hud.as_ref().is_some_and(|h| h.phase.phase == Phase::MatchEnd);
    let at = if over { v2(520.0, H - 72.0) } else { v2(W / 2.0, H - 150.0) };
    pen.at(at + v2(0.0, 260.0 * (1.0 - come)), 0.0, V2::ONE, |pen| {
        for i in 0..18u32 {
            let a = i as f32 / 18.0 * TAU + age * 0.5;
            let far = 60.0 + 300.0 * smooth(age / 0.7) * (0.7 + 0.3 * hash(i));
            let at = V2::from_angle(a) * v2(far * 1.25, far * 0.42);
            let fade = 1.0 - smooth((age - 0.5) / 1.2);
            super::icons::star(
                pen,
                at,
                13.0,
                rgb([YELLOW, ORANGE, BLUE][i as usize % 3]).with_alpha(fade),
            );
        }
        let r = rect(-w / 2.0, -66.0, w, 132.0);
        pen.panel(r, 30.0);
        pen.round_line(r.grow(3.0), 33.0, 5.0, rgb(YELLOW));
        pen.at(v2(0.0, -68.0), -0.012, V2::ONE, |pen| {
            let title = if s.couch() {
                format!("{} UNLOCKED", s.settings.profiles[*seat].name.to_uppercase())
            } else {
                "UNLOCKED!".into()
            };
            let style = display(25.0, rgb(INK));
            let w = pen.width(&title, style) + 50.0;
            pen.round(rect(-w / 2.0, -20.0, w, 40.0), 20.0, rgb(YELLOW));
            pen.text(&title, V2::ZERO, style);
        });
        let n = goal.gives.len() as f32;
        let mut show = look;
        for item in goal.gives {
            // All of it at once, where that is possible.
            if !matches!(item.0, Slot::Trail | Slot::Pop | Slot::Pose) {
                item.0.set(&mut show, item.1);
            }
        }
        prizes(pen, goal, v2(-w / 2.0 + 62.0, 4.0), 37.0, show, stages);
        let x = -w / 2.0 + 30.0 + n * 92.0;
        let names: Vec<_> = goal.gives.iter().map(|i| i.name()).collect();
        let room = w / 2.0 - x - 24.0;
        pen.text_fit(&names.join(" + "), v2(x, -14.0), room, display(28.0, rgb(CREAM)).left());
        pen.text_fit(goal.text, v2(x, 24.0), room, body(21.0, rgb(LILAC)).left());
    });
}
/// Seconds that takes.
pub const PARTY: f32 = 5.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_stay_short() {
        assert_eq!(
            (short(9999), short(12_345), short(2_500_000)),
            ("9999".into(), "12.3k".into(), "2.5M".into())
        );
        assert_eq!(
            (duration(59.0), duration(3600.0 * 12.0 + 65.0)),
            ("0 min".into(), "12 h 01".into())
        );
        assert_eq!(ago(u64::MAX), "just now");
        assert!(ago(1000).ends_with("days ago"));
    }
}
