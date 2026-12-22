//! Public rooms to look at, join or watch. [`Browser`] is what is known about them, free of
//! Godot types; the rest draws it.

use super::icons::glyph;
use super::kit::*;
use super::pages::{PageNode, page, window};
use super::rules::{mode_icon, mode_name};
use super::teams::emblem;
use super::{Action, Ctx, Page, Shared};
use godot::classes::Control;
use godot::prelude::*;
use tumblefire_core::protocol::*;

/// The server takes a question per second on average; there is no need for that many.
const EVERY: f64 = 5.0;
/// The least between two questions, whoever asks.
const PAUSE: f64 = 1.2;
const ROWS: usize = 6;

#[derive(Clone, Debug, Default)]
pub struct Browser {
    /// Best first. `None`: not known yet.
    rooms: Option<Vec<RoomSummary>>,
    pub error: Option<String>,
    /// Only this mode.
    pub mode: Option<Mode>,
    /// Only those one could play in.
    pub space: bool,
    pub page: usize,
    /// Since the last question.
    since: f64,
    asking: bool,
    wanted: bool,
}

pub fn has_space(r: &RoomSummary) -> bool {
    r.humans < r.max_players
}

impl Browser {
    /// Looks again at once.
    pub fn open(&mut self) {
        *self = Self { mode: self.mode, space: self.space, wanted: true, ..Self::default() };
        self.since = PAUSE;
    }
    pub fn refresh(&mut self) {
        self.wanted = true;
    }
    pub fn busy(&self) -> bool {
        self.asking || self.wanted
    }

    /// Whether to ask the server now.
    pub fn update(&mut self, dt: f64) -> bool {
        self.since += dt;
        let due = self.since >= if self.wanted { PAUSE } else { EVERY };
        let ask = due && !self.asking;
        if ask {
            (self.since, self.asking, self.wanted) = (0.0, true, false);
        }
        ask
    }
    pub fn answered(&mut self, answer: Result<Vec<RoomSummary>, String>) {
        self.asking = false;
        match answer {
            Ok(mut rooms) => {
                // Company first; the order should not change much from one look to the next.
                rooms.sort_by(|a, b| {
                    let key = |r: &RoomSummary| (!has_space(r), std::cmp::Reverse(r.humans));
                    key(a).cmp(&key(b)).then_with(|| a.code.cmp(&b.code))
                });
                (self.rooms, self.error) = (Some(rooms), None);
            }
            // What was there before may be out of date.
            Err(why) => (self.rooms, self.error) = (None, Some(why)),
        }
        self.page = self.page.min(self.pages() - 1);
    }

    pub fn known(&self) -> bool {
        self.rooms.is_some()
    }
    pub fn total(&self) -> usize {
        self.rooms.as_ref().map_or(0, Vec::len)
    }
    /// Those that pass the filters.
    pub fn found(&self) -> Vec<&RoomSummary> {
        let all = self.rooms.iter().flatten();
        let all = all.filter(|r| self.mode.is_none_or(|m| m == r.mode));
        all.filter(|r| !self.space || has_space(r)).collect()
    }
    pub fn pages(&self) -> usize {
        self.found().len().div_ceil(ROWS).max(1)
    }
    fn row(&self, i: usize) -> Option<&RoomSummary> {
        self.found().into_iter().nth(self.page * ROWS + i)
    }
    /// Any mode, then each of them.
    pub fn next_mode(&mut self) {
        let at = self.mode.map_or(0, |m| m as usize + 1);
        self.mode = Mode::ALL.get(at).copied();
        self.page = 0;
    }
    pub fn turn(&mut self, by: i32) {
        self.page = (self.page as i32 + by).rem_euclid(self.pages() as i32) as usize;
    }
}

/// What is going on in a room.
fn state_line(r: &RoomSummary) -> String {
    match r.phase {
        _ if r.round == 0 => "Warming up".into(),
        Phase::Warmup => "On hold".into(),
        Phase::MatchEnd => "Match just ended".into(),
        _ => format!("Round {}", r.round),
    }
}

const FRAME: Rect2 = rect(160.0, 110.0, 1600.0, 860.0);

pub fn build(ctx: &Ctx, root: &Gd<Control>) -> PageNode {
    let root = page(root);
    window(ctx, &root, FRAME, "PUBLIC ROOMS");
    let change = |f: fn(&mut Browser)| {
        let c = ctx.clone();
        move || f(&mut c.shared.borrow_mut().browser)
    };
    // Filters
    let c = ctx.clone();
    let r = rect(200.0, 178.0, 340.0, 60.0);
    let mode =
        button_with(ctx, &root, r, 0x6a5aa8, change(Browser::next_mode), move |pen, size| {
            let mode = c.shared.borrow().browser.mode;
            let text = mode.map_or("Any mode", mode_name);
            let icon = mode.map_or("star", mode_icon);
            glyph(pen, icon, v2(34.0, size.y / 2.0), 14.0, rgb(CREAM), rgb(0x6a5aa8));
            let style = display(25.0, rgb(CREAM)).left();
            pen.text_fit(text, v2(62.0, size.y / 2.0), size.x - 76.0, style);
        });
    let c = ctx.clone();
    let space = |b: &mut Browser| (b.space, b.page) = (!b.space, 0);
    let r = rect(560.0, 178.0, 270.0, 60.0);
    button_with(ctx, &root, r, 0x6a5aa8, change(space), move |pen, size| {
        let on = c.shared.borrow().browser.space;
        let at = v2(36.0, size.y / 2.0);
        pen.round(Rect2::new(at - v2(15.0, 15.0), v2(30.0, 30.0)), 9.0, rgb(INK));
        if on {
            glyph(pen, "check", at, 10.0, rgb(YELLOW), rgb(INK));
        }
        let style = display(25.0, rgb(CREAM)).left();
        pen.text_fit("Has space", v2(66.0, size.y / 2.0), size.x - 80.0, style);
    });
    let c = ctx.clone();
    let r = rect(1470.0, 178.0, 250.0, 60.0);
    button_with(ctx, &root, r, BLUE, change(Browser::refresh), move |pen, size| {
        let busy = c.shared.borrow().browser.busy();
        let turn = if busy { time() * 6.0 } else { 0.0 };
        pen.at(v2(38.0, size.y / 2.0), turn, V2::ONE, |pen| {
            glyph(pen, "reload", V2::ZERO, 14.0, rgb(CREAM), rgb(BLUE));
        });
        let style = display(25.0, rgb(CREAM)).left();
        pen.text("REFRESH", v2(66.0, size.y / 2.0), style);
    });
    let c = ctx.clone();
    sketch(ctx, &root, rect(860.0, 208.0, 1.0, 1.0), move |pen| {
        let s = c.shared.borrow();
        let b = &s.browser;
        let text = match (b.known(), b.found().len(), b.total()) {
            (false, ..) => String::new(),
            (_, n, all) if n < all => format!("{n} of {all} rooms"),
            (_, 1, _) => "1 room".into(),
            (_, n, _) => format!("{n} rooms"),
        };
        pen.text(&text, v2(0.0, -11.0), display(23.0, rgb(CREAM)).left());
        let server = format!("on {}", s.server);
        pen.text_fit(&server, v2(0.0, 15.0), 580.0, body(18.0, rgb(GREY)).left());
    });

    // The list
    let c = ctx.clone();
    sketch(ctx, &root, FRAME, move |pen| list(pen, &c.shared.borrow()));
    let mut shown = vec![];
    for i in 0..ROWS {
        let y = row_y(i) + 14.0;
        let go = |spectate: bool| {
            let c = ctx.clone();
            move || {
                let code = c.shared.borrow().browser.row(i).map(|r| r.code.clone());
                if let Some(code) = code {
                    let room = RoomSelector::Code(code);
                    c.act(if spectate { Action::Watch(room) } else { Action::PlayOnline(room) });
                }
            }
        };
        let watch = button(ctx, &root, rect(1370.0, y, 160.0, 60.0), "WATCH", 0x6a5aa8, go(true));
        let c = ctx.clone();
        let r = rect(1546.0, y, 160.0, 60.0);
        let join = button_with(ctx, &root, r, 0x3fa655, go(false), move |pen, size| {
            let s = c.shared.borrow();
            let full = s.browser.row(i).is_some_and(|r| !has_space(r));
            let style = display(27.0, rgb(CREAM));
            pen.text(if full { "FULL" } else { "JOIN" }, size / 2.0, style);
        });
        shown.push((i, watch, join));
    }
    let c = ctx.clone();
    sketch(ctx, &root, rect(0.0, 0.0, 1.0, 1.0), move |_| {
        let s = c.shared.borrow();
        let want: Vec<_> = (0..ROWS).map(|i| s.browser.row(i).map(has_space)).collect();
        drop(s);
        for (i, watch, join) in &mut shown {
            for b in [&mut *watch, &mut *join] {
                if b.is_visible() != want[*i].is_some() {
                    b.set_visible(want[*i].is_some());
                }
            }
            let full = want[*i] == Some(false);
            if join.is_disabled() != full {
                join.set_disabled(full);
            }
        }
    });

    // Pages
    let mut turn = vec![];
    for (x, icon, by) in [(1370.0, "left", -1), (1646.0, "right", 1)] {
        let c = ctx.clone();
        let act = move || c.shared.borrow_mut().browser.turn(by);
        let r = rect(x, 880.0, 60.0, 60.0);
        turn.push(button_with(ctx, &root, r, 0x6a5aa8, act, move |pen, size| {
            glyph(pen, icon, size / 2.0, 14.0, rgb(CREAM), rgb(0x6a5aa8));
        }));
    }
    let c = ctx.clone();
    sketch(ctx, &root, rect(1538.0, 910.0, 1.0, 1.0), move |pen| {
        let (page, pages) = {
            let s = c.shared.borrow();
            (s.browser.page, s.browser.pages())
        };
        for b in &mut turn {
            if b.is_visible() != (pages > 1) {
                b.set_visible(pages > 1);
            }
        }
        if pages > 1 {
            let text = format!("{} / {pages}", page + 1);
            pen.text(&text, V2::ZERO, display(28.0, rgb(LILAC)));
        }
    });

    let act = |a: Action| {
        let c = ctx.clone();
        move || c.act(a.clone())
    };
    let y = 874.0;
    button(ctx, &root, rect(200.0, y, 200.0, 72.0), "BACK", GREY, act(Action::Back));
    let create = |public| act(Action::Setup(super::rules::Purpose::Create { public }));
    let r = rect(424.0, y, 330.0, 72.0);
    button(ctx, &root, r, "NEW PUBLIC ROOM", ORANGE, create(true));
    let r = rect(774.0, y, 330.0, 72.0);
    button(ctx, &root, r, "NEW PRIVATE ROOM", BLUE, create(false));
    let r = rect(1124.0, y, 220.0, 72.0);
    button(ctx, &root, r, "BY CODE", BLUE, act(Action::Open(Page::Join)));

    let mut node = PageNode::new(root, &mode);
    let c = ctx.clone();
    node.refresh = Box::new(move || c.shared.borrow_mut().browser.open());
    node
}

fn row_y(i: usize) -> f32 {
    260.0 + i as f32 * 100.0
}

fn list(pen: &mut Pen, s: &Shared) {
    let b = &s.browser;
    let mid = v2(FRAME.size.x / 2.0, 400.0);
    let sign = |pen: &mut Pen, icon, title: &str, text: &str, color| {
        glyph(pen, icon, mid - v2(0.0, 110.0), 46.0, color, rgb(PANEL));
        pen.text(title, mid, display(42.0, rgb(CREAM)));
        pen.paragraph(text, mid + v2(0.0, 64.0), 900.0, body(25.0, rgb(LILAC)));
    };
    if let Some(why) = &b.error {
        let why = format!("{}{}. Trying again in a moment.", why[..1].to_uppercase(), &why[1..]);
        return sign(pen, "cross", "Cannot see the rooms", &why, rgb(RED));
    }
    if !b.known() {
        let dots = ".".repeat(1 + (time() * 2.5) as usize % 3);
        pen.text(&format!("Looking around{dots}"), mid, display(42.0, rgb(LILAC)));
        return;
    }
    if b.total() == 0 {
        let text = "Open one yourself: bots keep you company until somebody comes along.";
        return sign(pen, "moon", "It is quiet here", text, rgb(PANEL_HI));
    }
    if b.found().is_empty() {
        let text = "There are other rooms, though: change the filters above.";
        return sign(pen, "target", "Nothing like that", text, rgb(PANEL_HI));
    }
    for i in 0..ROWS {
        let Some(room) = b.row(i) else { break };
        let y = row_y(i) - FRAME.position.y;
        let r = rect(40.0, y, FRAME.size.x - 80.0, 88.0);
        pen.round(r, 22.0, rgb(NIGHT));
        let cy = r.center().y;
        pen.circle(v2(92.0, cy), 31.0, rgb(ORANGE));
        glyph(pen, mode_icon(room.mode), v2(92.0, cy), 19.0, rgb(CREAM), rgb(ORANGE));
        let teams = if room.teams > 0 { format!(", {} teams", room.teams) } else { String::new() };
        let title = format!("{}{teams}", mode_name(room.mode));
        let style = display(29.0, rgb(CREAM)).left();
        pen.text_fit(&title, v2(142.0, cy - 16.0), 400.0, style);
        let line = format!("{}   |   {}", room.map, room.code);
        pen.text_fit(&line, v2(142.0, cy + 18.0), 400.0, body(20.0, rgb(LILAC)).left());

        // Who is there: people, bots and free places.
        let (x, n) = (570.0, room.max_players.min(8));
        for k in 0..n {
            let at = v2(x + 11.0 + k as f32 * 25.0, cy - 15.0);
            let color = if k < room.humans {
                rgb(YELLOW)
            } else if k < room.players {
                rgb(GREY)
            } else {
                rgb(PANEL)
            };
            pen.circle(at, 10.0, color);
        }
        let bots = room.players.saturating_sub(room.humans);
        let mut who = format!("{} of {} playing", room.humans, room.max_players);
        if bots > 0 {
            who += &format!(", {bots} bot{}", if bots == 1 { "" } else { "s" });
        }
        if room.spectators > 0 {
            who += &format!(", {} watching", room.spectators);
        }
        pen.text_fit(&who, v2(x, cy + 18.0), 300.0, body(19.0, rgb(LILAC)).left());

        // How it stands
        let x = 890.0;
        pen.text(&state_line(room), v2(x, cy - 16.0), display(24.0, rgb(CREAM)).left());
        if room.teams > 0 {
            for (t, score) in room.scores.iter().enumerate() {
                let at = v2(x + 12.0 + t as f32 * 62.0, cy + 18.0);
                emblem(pen, at, 9.0, t as u8);
                pen.text(&score.to_string(), at + v2(18.0, 0.0), display(22.0, rgb(CREAM)).left());
            }
        } else {
            let best: Vec<_> = room.scores.iter().take(4).map(u8::to_string).collect();
            let text = match best.is_empty() {
                true => format!("first to {}", room.points_to_win),
                false => format!("{}  of {}", best.join(" - "), room.points_to_win),
            };
            pen.text(&text, v2(x, cy + 18.0), body(20.0, rgb(LILAC)).left());
        }
        if room.match_point {
            pen.round(rect(1030.0, cy - 32.0, 150.0, 30.0), 13.0, rgb(YELLOW));
            pen.text("MATCH POINT", v2(1105.0, cy - 17.0), display(18.0, rgb(INK)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(code: &str, humans: u8, mode: Mode) -> RoomSummary {
        RoomSummary {
            code: code.into(),
            players: 4,
            max_players: 4,
            humans,
            spectators: 0,
            mode,
            teams: 0,
            map: "Proving Ground".into(),
            phase: Phase::Playing,
            round: 2,
            points_to_win: 5,
            scores: vec![],
            match_point: false,
        }
    }
    fn codes(b: &Browser) -> Vec<&str> {
        b.found().iter().map(|r| r.code.as_str()).collect()
    }

    #[test]
    fn asks_no_more_often_than_it_should() {
        let mut b = Browser::default();
        b.open();
        assert!(b.update(0.0), "at once");
        assert!(!b.update(60.0), "still waiting for the answer");
        b.answered(Ok(vec![]));
        assert!(b.update(0.0));
        b.answered(Ok(vec![]));
        assert!(!b.update(EVERY - 0.1));
        b.refresh();
        assert!(b.busy() && b.update(0.0));
        b.answered(Ok(vec![]));
        for _ in 0..10 {
            b.refresh();
        }
        assert!(!b.update(PAUSE - 0.1));
        assert!(b.update(0.2));
        assert!(!b.update(0.2));
    }

    #[test]
    fn sorts_and_filters() {
        let mut b = Browser::default();
        b.answered(Ok(vec![
            room("FULL", 4, Mode::Stock),
            room("BBBB", 1, Mode::Stock),
            room("CCCC", 3, Mode::HotPotato),
            room("AAAA", 1, Mode::Stock),
        ]));
        assert_eq!(codes(&b), ["CCCC", "AAAA", "BBBB", "FULL"]);
        b.space = true;
        assert_eq!(codes(&b), ["CCCC", "AAAA", "BBBB"]);
        b.mode = Some(Mode::Stock);
        assert_eq!(codes(&b), ["AAAA", "BBBB"]);
        assert_eq!((b.total(), b.row(1).unwrap().code.as_str()), (4, "BBBB"));
        for _ in 0..=Mode::ALL.len() {
            b.next_mode();
        }
        assert_eq!(b.mode, Some(Mode::Stock), "all the way round");
    }

    #[test]
    fn errors_replace_the_list_until_there_is_a_new_one() {
        let mut b = Browser::default();
        b.answered(Ok((0..15).map(|i| room(&format!("R{i:03}"), 1, Mode::Stock)).collect()));
        assert_eq!(b.pages(), 3);
        b.turn(-1);
        assert_eq!((b.page, b.row(2).unwrap().code.as_str()), (2, "R014"));
        assert!(b.row(3).is_none());
        b.answered(Err("nothing is listening there".into()));
        assert!(!b.known() && b.error.is_some() && b.page == 0);
        b.answered(Ok(vec![]));
        assert!(b.known() && b.error.is_none());
    }

    #[test]
    fn what_goes_on() {
        let mut r = room("AAAA", 1, Mode::Stock);
        assert_eq!(state_line(&r), "Round 2");
        r.phase = Phase::Warmup;
        assert_eq!(state_line(&r), "On hold");
        r.round = 0;
        assert_eq!(state_line(&r), "Warming up");
    }
}
