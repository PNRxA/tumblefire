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
use super::wardrobe::{Stage, count, lock, sample};
use super::{Action, Ctx, Shared};
use crate::progress::goals::{GOALS, Goal, Item, Slot};
use crate::progress::{Match, Record, Totals, mode_key};
use godot::classes::Control;
use godot::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::f32::consts::TAU;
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
    button_with(ctx, &root, rect(1296.0, 158.0, 244.0, 58.0), PLAIN, next, move |pen, size| {
        let s = c.shared.borrow();
        let p = &s.settings.profiles[s.selected];
        blob(pen, v2(36.0, size.y / 2.0 + 2.0), 18.0, p.look, Pose::default());
        let style = label_style(25.0).left();
        pen.text_fit(&p.name, v2(64.0, size.y / 2.0), size.x - 78.0, style);
    });
    let c = ctx.clone();
    button(ctx, &root, rect(1560.0, 158.0, 250.0, 58.0), "DONE", GO, move || c.act(Action::Back));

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

/// A number to be proud of, on a scrap of paper with a mark in some colour.
fn tile(pen: &mut Pen, r: Rect2, label: &str, value: &str, color: u32) {
    pen.slip(r);
    let p = r.position;
    pen.fill(rect(p.x + 12.0, p.y + 16.0, 9.0, 52.0), rgb(INK));
    pen.fill(rect(p.x + 12.0, p.y + 16.0, 6.0, 49.0), rgb(color));
    pen.text_fit(value, p + v2(32.0, 43.0), r.size.x - 56.0, stencil(56.0, rgb(INK)).left());
    pen.text_fit(label, p + v2(14.0, 87.0), r.size.x - 28.0, body(23.0, rgb(INK)).left());
}

/// A share, as a number and as a bar.
fn share_of(pen: &mut Pen, r: Rect2, share: f32, color: Color, label: &str) {
    let (x, y) = (r.position.x, r.position.y);
    let share = clamp01(share);
    let mid = x + r.size.x / 2.0;
    pen.text(&format!("{:.0}%", share * 100.0), v2(mid, y + 48.0), stencil(58.0, rgb(PAPER)));
    pen.progress(rect(x, y + 88.0, r.size.x, 22.0), share, color, 4);
    pen.text(label, v2(mid, y + 134.0), body(23.0, rgb(PAPER_EDGE)));
}

fn heading(pen: &mut Pen, at: V2, text: &str) {
    pen.strip(text, at - v2(10.0, 0.0), 25.0, rgb(PAPER));
}

fn overview_tab(pen: &mut Pen, s: &Shared) {
    let r = s.record();
    let t = &r.ranked;
    let ratio = |a: u32, b: u32| if b == 0 { 0.0 } else { a as f32 / b as f32 };

    // The person themself
    let me = rect(0.0, 0.0, 330.0, 420.0);
    pen.at(me.center(), -0.012, V2::ONE, |pen| {
        let color = blob::player_color(s.settings.profiles[s.selected].look);
        pen.poster(me.size - v2(10.0, 16.0), color);
        let photo = rect(-140.0, -178.0, 280.0, 254.0);
        pen.portrait_plate(photo, color);
        pen.photo(photo, false, true);
    });
    pedestal(pen, v2(165.0, 252.0), 74.0, s.settings.profiles[s.selected].look);
    let name = &s.settings.profiles[s.selected].name;
    pen.text_fit(name, v2(165.0, 326.0), 270.0, stencil(42.0, rgb(INK)));
    let have = r.unlocked.len();
    let all: usize = GOALS.iter().map(|g| g.gives.len()).sum();
    pen.text(&format!("{have} of {all} things unlocked"), v2(165.0, 366.0), body(24.0, rgb(INK)));

    // Headlines
    let tiles = [
        ("matches won", format!("{}", t.wins), YELLOW),
        ("rounds won", format!("{}", t.round_wins), ORANGE),
        ("knock-outs", short(t.kills as u64), RED),
        ("damage dealt", short(t.damage), BLUE),
        ("best streak", r.best.streak.to_string(), GREEN),
        ("time in the arena", duration(t.seconds), QUIET),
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
    pen.well(box_);
    let dials = [
        ("matches won", ratio(t.wins, t.matches), YELLOW),
        ("rounds won", ratio(t.round_wins, t.rounds), ORANGE),
        ("shots that hit", t.accuracy(), BLUE),
        ("own goals", ratio(t.blunders, t.deaths), QUIET),
    ];
    for (i, (label, share, color)) in dials.into_iter().enumerate() {
        let r = rect(374.0 + i as f32 * 212.0, 254.0, 190.0, 160.0);
        share_of(pen, r, share, rgb(color), label);
    }

    // Favourite card
    let fav = rect(1244.0, 0.0, 456.0, 420.0);
    pen.well(fav);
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
                pen.text(&n.to_string(), v2(x, y), stencil(54.0, rgb(PAPER)).left());
                pen.text(label, v2(x, y + 38.0), body(23.0, rgb(PAPER_EDGE)).left());
            }
        }
        None => {
            pen.at(fav.center() + v2(0.0, 20.0), -0.03, v2(0.5, 0.5), cards::back);
        }
    }

    // How it has been going: the last matches, oldest first.
    let form = rect(0.0, 440.0, 560.0, 300.0);
    pen.well(form);
    heading(pen, form.position + v2(24.0, 30.0), "FORM");
    let recent: Vec<&Match> = r.recent.iter().take(14).collect();
    if recent.is_empty() {
        let text = "Play a match, and it shows up here.";
        pen.text(text, form.center(), body(25.0, rgb(PAPER_EDGE)));
    }
    let base = form.end().y - 44.0;
    for k in 1..4 {
        // Where the third, second and first would be among four.
        pen.fill(rect(24.0, base - 37.5 * k as f32 - 37.5, 512.0, 2.0), rgb(PANEL_HI));
    }
    pen.fill(rect(24.0, base, 512.0, 4.0), rgb(PAPER_EDGE));
    for (i, m) in recent.iter().rev().enumerate() {
        let x = 24.0 + 512.0 * (i as f32 + 0.5) / recent.len().max(8) as f32;
        let share = 1.0 - (m.place.max(1) - 1) as f32 / m.players.max(2) as f32;
        let h = 150.0 * share;
        let won = m.place == 1;
        let color = rgb(match (won, m.easy) {
            (true, false) => YELLOW,
            (true, true) => crate::style::colors::YELLOW_LOW,
            (_, false) => QUIET,
            _ => GREY,
        });
        // Strips of paper pasted next to each other.
        pen.fill(rect(x - 11.0, base - h - 2.0, 28.0, h + 2.0), rgb(INK));
        pen.fill(rect(x - 14.0, base - h, 28.0, h), color);
        if won {
            glyph(pen, "crown", v2(x, base - h - 17.0), 11.0, rgb(YELLOW), rgb(NIGHT));
        }
        pen.text(&m.place.to_string(), v2(x, base + 22.0), stencil(20.0, rgb(PAPER)));
    }

    // Modes
    let modes = rect(580.0, 440.0, 540.0, 300.0);
    pen.well(modes);
    heading(pen, modes.position + v2(24.0, 30.0), "MATCHES WON BY MODE");
    let step = 232.0 / Mode::ALL.len() as f32;
    for (i, mode) in Mode::ALL.into_iter().enumerate() {
        let y = modes.position.y + 58.0 + step * (i as f32 + 0.5);
        let tally = r.modes.get(&mode_key(mode)).copied().unwrap_or_default();
        pen.stamp(mode_icon(mode), v2(618.0, y), 19.0, rgb(INK), rgb(PAPER_EDGE));
        pen.text_fit(mode_name(mode), v2(650.0, y), 190.0, body(24.0, rgb(PAPER)).left());
        let bar = rect(850.0, y - 11.0, 176.0, 22.0);
        pen.progress(bar, ratio(tally.won, tally.played), rgb(ORANGE), 1);
        let text = format!("{}/{}", tally.won, tally.played);
        pen.text(&text, v2(1102.0, y), stencil(23.0, rgb(PAPER)).right());
    }

    // What next
    let next = rect(1140.0, 440.0, 560.0, 300.0);
    pen.well(next);
    heading(pen, next.position + v2(24.0, 30.0), "WHAT'S NEXT");
    for (i, goal) in r.next_goals().into_iter().take(4).enumerate() {
        let y = next.position.y + 78.0 + i as f32 * 60.0;
        let x = next.position.x + 24.0;
        pen.text_fit(goal.text, v2(x, y), 390.0, body(24.0, rgb(PAPER)).left());
        pen.text(
            &count(goal, r),
            v2(next.end().x - 24.0, y),
            stencil(20.0, rgb(PAPER_EDGE)).right(),
        );
        pen.progress(rect(x, y + 17.0, 512.0, 14.0), goal.share(r), rgb(YELLOW), 1);
    }
}

// ---------------------------------------------------------------- unlocks

/// What a goal gives, in a row starting at `x`.
fn prizes(pen: &mut Pen, goal: &Goal, at: V2, r: f32, look: PlayerLook, stages: &mut Stages) {
    for (i, &item) in goal.gives.iter().enumerate() {
        let c = at + v2(i as f32 * r * 2.5, 0.0);
        let square = v2(r, r) * 1.14;
        pen.round(Rect2::new(c - square, square * 2.0), 0.0, rgb(PANEL));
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
        let hold = Hold { hot, ..Default::default() };
        let all = rect(4.0, 4.0, size.x - 10.0, size.y - 12.0);
        let size = all.end();
        let by = pen.bill(all, rgb(if done { GREEN } else { QUIET }), hold);
        let ink = rgb(INK);
        let title = goal.title.to_uppercase();
        pen.text_fit(&title, v2(22.0, 32.0) + by, size.x - 200.0, stencil(30.0, ink).left());
        pen.text_fit(goal.text, v2(22.0, 64.0) + by, size.x - 44.0, body(23.0, ink).left());
        let look = s.settings.profiles[s.selected].look;
        prizes(pen, goal, v2(52.0, 116.0) + by, 27.0, look, &mut stages.borrow_mut());
        let names: Vec<_> = goal.gives.iter().map(|i| i.name()).collect();
        let x = 52.0 + goal.gives.len() as f32 * 67.5 - 24.0;
        let style = body(20.0, ink).left();
        let at = v2(x, if done { 116.0 } else { 102.0 }) + by;
        pen.text_fit(&names.join(", "), at, size.x - x - 20.0, style);
        if done {
            pen.tick(v2(size.x - 34.0, 34.0) + by, 15.0, true, false);
        } else {
            lock(pen, v2(size.x - 32.0, 30.0) + by, 11.0, ink);
            let text = count(goal, r);
            pen.text(&text, v2(size.x - 54.0, 32.0) + by, stencil(20.0, ink).right());
            let bar = rect(x + by.x, 122.0 + by.y, size.x - x - 24.0, 16.0);
            pen.progress(bar, goal.share(r), rgb(YELLOW), 1);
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
        let ink = rgb(INK);
        if hot {
            pen.round(Rect2::new(V2::ZERO, size), 0.0, rgb(YELLOW));
        }
        pen.slip(rect(4.0, 4.0, size.x - 12.0, size.y - 12.0));
        let y = size.y / 2.0 - 2.0;
        let place = m.place.to_string();
        if won {
            pen.burst(&place, v2(54.0, y), 37.0);
        } else {
            let color = rgb(match m.place {
                2 => crate::style::colors::STEEL_LIGHT,
                3 => 0xd08a5a,
                _ => PAPER_WHITE,
            });
            pen.at(v2(54.0, y), -0.06, V2::ONE, |pen| {
                pen.note(rect(-26.0, -28.0, 52.0, 54.0), color);
                pen.text(&place, v2(0.0, -1.0), stencil(38.0, ink));
            });
        }
        let mode = Mode::ALL.into_iter().find(|&x| mode_key(x) == m.mode);
        let title =
            if won { "WON".to_string() } else { format!("PLACE {} OF {}", m.place, m.players) };
        pen.text(&title, v2(108.0, y - 15.0), stencil(30.0, ink).left());
        let style = body(22.0, ink).left();
        pen.text(&ago(m.when), v2(108.0, y + 18.0), style);
        if let Some(mode) = mode {
            pen.stamp(mode_icon(mode), v2(372.0, y), 24.0, rgb(PAPER_WHITE), rgb(ORANGE));
            let style = stencil(25.0, ink).left();
            pen.text_fit(&mode_name(mode).to_uppercase(), v2(410.0, y - 15.0), 250.0, style);
        }
        let map = map_names.get(&m.map).unwrap_or(&m.map);
        pen.text_fit(map, v2(410.0, y + 18.0), 250.0, style);
        glyph(pen, "skull", v2(700.0, y), 17.0, ink, rgb(PAPER_EDGE));
        pen.text(&m.kills.to_string(), v2(730.0, y), stencil(34.0, ink).left());
        if m.easy {
            pen.stamped("JUST FOR FUN", v2(860.0, y), 17.0, rgb(0x746d62), -0.06);
        }
        let owned = super::state::stacks(&m.cards);
        let room = 13;
        for (k, &(id, n)) in owned.iter().take(room).enumerate() {
            cards::chip(pen, id, v2(985.0 + k as f32 * 50.0, y), 42.0, n);
        }
        if owned.len() > room {
            let at = v2(985.0 + room as f32 * 50.0, y);
            pen.text(&format!("+{}", owned.len() - room), at, stencil(24.0, ink));
        }
    };
    let c = ctx.clone();
    sketch(ctx, root, BODY, move |pen| {
        if c.shared.borrow().record().recent.is_empty() {
            let mid = BODY.size / 2.0;
            let text = "Finish one, and it will be remembered here.";
            pen.notice(mid, v2(700.0, 380.0), "cards", "No matches yet", text, rgb(VIOLET));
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
            let title =
                if list.len() > 1 { &s.settings.profiles[*seat].name } else { "YOUR MATCH" };
            let color = if list.len() > 1 { blob::player_color(look) } else { rgb(PAPER) };
            let place = format!("{} of {}", m.entry.place, m.entry.players);
            let style = display(25.0, rgb(if m.entry.place == 1 { YELLOW } else { PAPER }));
            let room = w - 64.0 - pen.width(&place, style);
            pen.text(&place, p + v2(w - 24.0, 32.0), style.right());
            let title_w = pen.width(title, stencil(25.0, color)) + 28.0;
            pen.at(p + v2(14.0, 30.0), 0.0, v2((room / title_w).min(1.0), 1.0), |pen| {
                pen.strip(title, V2::ZERO, 25.0, color);
            });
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
                pen.text(value, at, stencil(38.0, rgb(PAPER)));
                pen.text_fit(label, at + v2(0.0, 30.0), step - 6.0, body(20.0, rgb(PAPER_EDGE)));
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
                    news.push((text, QUIET));
                }
            }
            if !m.ranked {
                let text =
                    if w < 260.0 { "Just for fun" } else { "Just for fun: counted separately" };
                news.push((text.into(), QUIET));
            }
            let (text, color) = &news[(age / 2.6) as usize % news.len()];
            let line = rect(p.x + 14.0, r.end().y - 46.0, w - 28.0, 34.0);
            pen.round(line, 0.0, rgb(*color));
            pen.text_fit(text, line.center(), w - 50.0, body(22.0, rgb(INK)));
        });
    }
}

/// Something has been unlocked: a banner in the corner, over whatever is going on.
pub fn celebrate(pen: &mut Pen, s: &Shared, stages: &mut Stages) {
    let Some((seat, goal, age)) = s.extra.unlocks.front() else { return };
    let come = back_out(age / 0.4).min(smooth((PARTY - age) / 0.3)).max(0.0);
    let look = s.settings.profiles[*seat].look;
    let title = if s.couch() {
        format!("{} UNLOCKED", s.settings.profiles[*seat].name.to_uppercase())
    } else {
        "UNLOCKED!".into()
    };
    let mut show = look;
    for item in goal.gives {
        // All of it at once, where that is possible.
        if !matches!(item.0, Slot::Trail | Slot::Pop | Slot::Pose) {
            item.0.set(&mut show, item.1);
        }
    }
    let names: Vec<_> = goal.gives.iter().map(|i| i.name()).collect();
    let names = names.join(" + ").to_uppercase();
    let (ink, n) = (rgb(INK), goal.gives.len() as f32);
    // Below the podium, next to the table of results.
    let phase = s.hud.as_ref().map(|h| h.phase.phase);
    let over = phase == Some(Phase::MatchEnd);
    let fight = !s.covered && matches!(phase, Some(Phase::Countdown | Phase::Playing));
    if s.covered && !over || fight {
        // Pages have their buttons down there: a thin strip below their windows is all there is.
        // It must not hide a fight either. Between the panels of a couch there is less room.
        let style = stencil(26.0, ink).left();
        let title_w = pen.width(&title, style) + 36.0;
        let from = title_w + 12.0 + n * 56.0;
        let w = (from + pen.width(&names, style) + 28.0).min(if fight { 620.0 } else { 1500.0 });
        let top = if fight { FIGHT_TOP } else { STRIP_TOP };
        let at = v2((W - w) / 2.0, top + 100.0 * (1.0 - come));
        pen.at(at, 0.0, V2::ONE, |pen| {
            pen.note(rect(0.0, 0.0, w, STRIP), rgb(PAPER));
            pen.round(rect(-4.0, -3.0, title_w, STRIP + 6.0), 0.0, rgb(YELLOW));
            pen.text(&title, v2(14.0, STRIP / 2.0), style);
            prizes(pen, goal, v2(title_w + 34.0, STRIP / 2.0), 22.0, show, stages);
            pen.text_fit(&names, v2(from, STRIP / 2.0), w - from - 16.0, style);
        });
        return;
    }
    let w = 620.0;
    let at = if over { v2(520.0, H - 72.0) } else { v2(W / 2.0, H - 150.0) };
    pen.at(at + v2(0.0, 260.0 * (1.0 - come)), 0.0, V2::ONE, |pen| {
        for i in 0..18u32 {
            let a = i as f32 / 18.0 * TAU + age * 0.5;
            let far = 60.0 + 300.0 * smooth(age / 0.7) * (0.7 + 0.3 * hash(i));
            let at = V2::from_angle(a) * v2(far * 1.25, far * 0.42);
            let fade = 1.0 - smooth((age - 0.5) / 1.2);
            let color = rgb([YELLOW, ORANGE, BLUE][i as usize % 3]).with_alpha(fade);
            super::icons::star(pen, at, 13.0, color);
        }
        // A bill, fresh from the press.
        pen.at(V2::ZERO, -0.012, V2::ONE, |pen| {
            pen.round(rect(-w / 2.0, -66.0, w, 132.0).grow(8.0), 0.0, rgb(YELLOW));
            pen.poster(v2(w, 132.0), rgb(YELLOW));
            pen.strip(&title, v2(-w / 2.0 + 40.0, -64.0), 27.0, rgb(YELLOW));
        });
        prizes(pen, goal, v2(-w / 2.0 + 62.0, 8.0), 37.0, show, stages);
        let x = -w / 2.0 + 30.0 + n * 92.0;
        let room = w / 2.0 - x - 24.0;
        pen.text_fit(&names, v2(x, -8.0), room, stencil(34.0, ink).left());
        pen.text_fit(goal.text, v2(x, 30.0), room, body(24.0, ink).left());
    });
}
/// Between the windows of all pages and the lower edge of the screen.
const STRIP: f32 = 48.0;
const STRIP_TOP: f32 = 1022.0;
/// Above "out until next round" and the code of the room.
const FIGHT_TOP: f32 = 936.0;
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
